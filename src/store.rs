use crate::prelude::*;

use crate::*;
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct Store {
    #[serde(default = "store_schema_version")]
    pub(crate) schema_version: u32,
    pub(crate) projects: Vec<Project>,
    pub(crate) sessions: Vec<Session>,
    #[serde(default)]
    pub(crate) pending_cancellations: Vec<Uuid>,
    #[serde(default)]
    pub(crate) notifications_enabled: bool,
    #[serde(default = "default_auto_approve_workspace_prompts")]
    pub(crate) auto_approve_workspace_prompts: bool,
    #[serde(default)]
    pub(crate) theme: AppTheme,
    #[serde(default)]
    pub(crate) language: Language,
    #[serde(default)]
    pub(crate) terminal_font: TerminalFont,
    #[serde(default)]
    pub(crate) native_session_references: Vec<NativeSessionReference>,
    #[serde(default)]
    pub(crate) cli_handoffs: Vec<CliHandoff>,
    #[serde(default)]
    pub(crate) agent_launch_presets: Vec<AgentLaunchPreset>,
    #[serde(default)]
    pub(crate) search_engine_mode: SearchEngineMode,
    /// Change 307: side by side or interleaved; a store from before it reads
    /// as side by side, and so does a layout a newer build added — one
    /// unknown preference must not reject the whole store.
    #[serde(default, deserialize_with = "lenient_diff_layout")]
    pub(crate) diff_layout: DiffLayout,
    /// Change 346 (#13): folder picker sort order and hidden-folder visibility;
    /// older stores default to Name ascending with hidden folders off, and
    /// unknown values from a newer build fall back field-by-field.
    #[serde(default, deserialize_with = "lenient_folder_picker_view")]
    pub(crate) folder_picker_view: FolderPickerView,
    /// Projects a paired phone registered with `AddProject`. A folder nobody
    /// chose at this Mac never has its trust question answered automatically,
    /// whatever `auto_approve_workspace_prompts` says.
    #[serde(default)]
    pub(crate) remote_added_projects: Vec<Uuid>,
}

impl Default for Store {
    fn default() -> Self {
        Self {
            schema_version: STORE_SCHEMA_VERSION,
            projects: Vec::new(),
            sessions: Vec::new(),
            pending_cancellations: Vec::new(),
            notifications_enabled: false,
            auto_approve_workspace_prompts: default_auto_approve_workspace_prompts(),
            theme: AppTheme::default(),
            language: Language::default(),
            terminal_font: TerminalFont::default(),
            native_session_references: Vec::new(),
            cli_handoffs: Vec::new(),
            agent_launch_presets: Vec::new(),
            search_engine_mode: SearchEngineMode::default(),
            diff_layout: DiffLayout::default(),
            folder_picker_view: FolderPickerView::default(),
            remote_added_projects: Vec::new(),
        }
    }
}

/// Read `diff_layout`, taking a value this build does not know as the
/// default (change 307, found by formal-verifier): a strict enum would make
/// a downgrade set every project aside as a corrupt store.
fn lenient_diff_layout<'de, D>(deserializer: D) -> std::result::Result<DiffLayout, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let value = serde_json::Value::deserialize(deserializer)?;
    Ok(serde_json::from_value(value).unwrap_or_default())
}

/// Read `folder_picker_view` field-by-field so an unknown sort key or wrong
/// type from a newer build falls back cleanly without rejecting the store.
fn lenient_folder_picker_view<'de, D>(
    deserializer: D,
) -> std::result::Result<FolderPickerView, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let value = serde_json::Value::deserialize(deserializer)?;
    let Some(object) = value.as_object() else {
        return Ok(FolderPickerView::default());
    };
    let sort = object
        .get("sort")
        .and_then(|sort_val| {
            let sort_obj = sort_val.as_object()?;
            let key = sort_obj
                .get("key")
                .and_then(|v| serde_json::from_value::<FolderSortKey>(v.clone()).ok())
                .unwrap_or_default();
            let descending = sort_obj
                .get("descending")
                .and_then(serde_json::Value::as_bool)
                .unwrap_or(false);
            Some(FolderSort { key, descending })
        })
        .unwrap_or_default();
    let show_hidden = object
        .get("show_hidden")
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(false);
    Ok(FolderPickerView { sort, show_hidden })
}

pub(crate) fn store_schema_version() -> u32 {
    STORE_SCHEMA_VERSION
}

/// Off unless the person turns it on. Answering a CLI's folder-trust question
/// for them lets a cloned repository's own settings (its hooks, environment and
/// MCP servers) run without anyone having read them, so a fresh install asks.
/// A store that already holds the field keeps the person's choice.
pub(crate) fn default_auto_approve_workspace_prompts() -> bool {
    false
}

#[derive(Debug)]
pub(crate) struct LoadedStore {
    pub(crate) store: Store,
    pub(crate) data_file: PathBuf,
    pub(crate) notice: Option<String>,
}

#[cfg_attr(
    not(test),
    must_use = "CommittedButNotSynced means the write committed on disk; handle both variants explicitly or call accept_best_effort_dir_sync() for auxiliary files"
)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum WriteOutcome {
    Durable,
    CommittedButNotSynced(String),
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct ToolStatus {
    pub(crate) git: bool,
    pub(crate) tmux: bool,
    pub(crate) codex: bool,
    pub(crate) claude: bool,
    pub(crate) antigravity: bool,
    pub(crate) opencode: bool,
    pub(crate) grok: bool,
    pub(crate) gh: bool,
}

/// Whether a tool can be launched at all, resolved the way a shell resolves a
/// command name. Availability is a filesystem question, so it is answered
/// without running anything: an earlier check spawned `--version` under a
/// fixed deadline, which raced startup time rather than installation and
/// reported Node-based CLIs that need seconds to boot as missing.
pub(crate) fn tool_available(tool: &str) -> bool {
    tool_available_in_path(tool, current_command_path().as_deref())
}

/// Checks whether `tool` is executable directly (if it contains `/`) or inside
/// any directory in `path` (change 346, #11).
pub(crate) fn tool_available_in_path(tool: &str, path: Option<&std::ffi::OsStr>) -> bool {
    if tool.contains('/') {
        return is_executable_file(Path::new(tool));
    }
    path.is_some_and(|paths| {
        std::env::split_paths(paths).any(|directory| is_executable_file(&directory.join(tool)))
    })
}

impl WriteOutcome {
    pub(crate) fn combine(self, other: Self) -> Self {
        match (self, other) {
            (Self::Durable, Self::Durable) => Self::Durable,
            (Self::CommittedButNotSynced(error), Self::Durable)
            | (Self::Durable, Self::CommittedButNotSynced(error)) => {
                Self::CommittedButNotSynced(error)
            }
            (Self::CommittedButNotSynced(first), Self::CommittedButNotSynced(second)) => {
                Self::CommittedButNotSynced(format!("{first}; {second}"))
            }
        }
    }

    /// Explicitly opt out of handling `CommittedButNotSynced` for existing
    /// `Result<()>` callers that write auxiliary files (preferences, hook
    /// scripts, caches, diff notes) where atomic rename suffices without
    /// surfacing a durability retry banner. New persistent-store writes must
    /// handle `WriteOutcome` explicitly instead of calling this method.
    pub(crate) fn accept_best_effort_dir_sync(self) {}
}

#[derive(Debug, Default)]
pub(crate) struct MigrationOutcome {
    pub(crate) notice: Option<String>,
    pub(crate) durability_retry_needed: bool,
}

/// Which install this process is (change 362). The two keep separate data
/// directories and separate tmux servers, so a development build can run
/// beside the stable one without reading or writing what the stable one owns.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Channel {
    Stable,
    Dev,
}

impl Channel {
    /// What an executable path and `CHANNEL_ENV` say. Either one is enough to
    /// make a process the development install and nothing makes one stable, so
    /// a development build can never be talked into the stable data.
    pub(crate) fn detect(executable: Option<&Path>, requested: Option<&str>) -> Self {
        let named = executable
            .and_then(Path::file_name)
            .is_some_and(|name| name == DEV_EXECUTABLE_NAME);
        if named || requested == Some(DEV_CHANNEL_VALUE) {
            Self::Dev
        } else {
            Self::Stable
        }
    }

    /// The `tmux -L` socket this install's sessions live on, or the default
    /// server.
    pub(crate) fn tmux_socket(self) -> Option<&'static str> {
        match self {
            Self::Stable => None,
            Self::Dev => Some(DEV_TMUX_SOCKET),
        }
    }
}

#[cfg(test)]
std::thread_local! {
    static TEST_CHANNEL_OVERRIDE: std::cell::Cell<Option<Channel>> =
        const { std::cell::Cell::new(None) };
}

/// The install this process is. Read once: neither the executable nor the
/// environment it was started with changes while it runs. The suite is always
/// the stable install unless a test says otherwise, whatever pane it runs in.
pub(crate) fn channel() -> Channel {
    #[cfg(test)]
    {
        TEST_CHANNEL_OVERRIDE
            .with(std::cell::Cell::get)
            .unwrap_or(Channel::Stable)
    }
    #[cfg(not(test))]
    {
        static CHANNEL: std::sync::OnceLock<Channel> = std::sync::OnceLock::new();
        *CHANNEL.get_or_init(|| {
            Channel::detect(
                std::env::current_exe().ok().as_deref(),
                std::env::var(CHANNEL_ENV).ok().as_deref(),
            )
        })
    }
}

/// Runs `f` as the given install on this thread, as `with_test_language` does
/// for the language.
#[cfg(test)]
pub(crate) fn with_test_channel<T>(channel: Channel, f: impl FnOnce() -> T) -> T {
    struct Reset(Option<Channel>);
    impl Drop for Reset {
        fn drop(&mut self) {
            let previous = self.0;
            TEST_CHANNEL_OVERRIDE.with(|cell| cell.set(previous));
        }
    }
    let previous = TEST_CHANNEL_OVERRIDE.with(|cell| cell.replace(Some(channel)));
    let _guard = Reset(previous);
    f()
}

pub(crate) fn app_data_directory() -> PathBuf {
    channel_data_directory(channel())
}

pub(crate) fn channel_data_directory(channel: Channel) -> PathBuf {
    let (application, fallback) = match channel {
        Channel::Stable => (STABLE_DATA_APPLICATION, ".operon"),
        Channel::Dev => (DEV_DATA_APPLICATION, ".operon-dev"),
    };
    ProjectDirs::from("com", "local", application)
        .map(|dirs| dirs.data_local_dir().to_path_buf())
        .unwrap_or_else(|| PathBuf::from(fallback))
}

/// The stable install's copy of a file in this install's data directory: the
/// same name, in the stable directory beside this one. Derived from the path
/// rather than from the home folder so that it follows wherever the data
/// directory was put.
pub(crate) fn stable_data_file(data_file: &Path) -> Option<PathBuf> {
    let directory = data_file.parent()?;
    let stable = channel_data_directory(Channel::Stable);
    Some(
        directory
            .parent()?
            .join(stable.file_name()?)
            .join(data_file.file_name()?),
    )
}

pub(crate) fn app_data_file() -> PathBuf {
    app_data_directory().join("store-v2.json")
}

/// Where builds released under the previous product name kept their data. The
/// rename moved the application-support directory with it, so a first launch
/// under the new name finds an empty directory and would otherwise present a
/// Mac with existing projects as a fresh install.
pub(crate) fn legacy_brand_data_directory() -> PathBuf {
    ProjectDirs::from("com", "local", "xirp-copy")
        .map(|dirs| dirs.data_local_dir().to_path_buf())
        .unwrap_or_else(|| PathBuf::from(".xirp-copy"))
}

/// Newest snapshot first. A Mac that ran both the protected index and the
/// pre-versioned one keeps the newer of the two, and every candidate is only
/// ever read: the originals stay in place as the pre-rename rollback path, the
/// same way `store.json` survives the `store-v2.json` migration.
///
/// None for the development install (change 362): what an earlier build left
/// behind is the stable install's to import, and a development build that took
/// it in would start from a copy of the very data it exists to stay out of.
pub(crate) fn legacy_app_data_files() -> Vec<PathBuf> {
    if channel() == Channel::Dev {
        return Vec::new();
    }
    let legacy_brand = legacy_brand_data_directory();
    vec![
        legacy_brand.join("store-v2.json"),
        app_data_directory().join("store.json"),
        legacy_brand.join("store.json"),
    ]
}

pub(crate) fn import_legacy_store_if_available(current: &Path) -> Result<MigrationOutcome> {
    import_first_legacy_store(current, &legacy_app_data_files())
}

/// The first candidate that exists decides the import; later ones are not
/// consulted, so an older snapshot can never overwrite a newer one.
pub(crate) fn import_first_legacy_store(
    current: &Path,
    candidates: &[PathBuf],
) -> Result<MigrationOutcome> {
    for legacy in candidates {
        let outcome = import_legacy_store_if_needed(current, legacy)?;
        if outcome.notice.is_some() {
            return Ok(outcome);
        }
    }
    Ok(MigrationOutcome::default())
}

pub(crate) fn instance_lock_file(store_path: &Path) -> Result<PathBuf> {
    let parent = store_path
        .parent()
        .ok_or_else(|| anyhow!(tf!("データファイルに親ディレクトリがありません")))?;
    Ok(parent.join(".operon-instance.lock"))
}

#[derive(Debug)]
pub(crate) enum InstanceLockError {
    AlreadyRunning(PathBuf),
    Unavailable(String),
}

impl std::fmt::Display for InstanceLockError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::AlreadyRunning(path) => formatter.write_str(&tf!(
                "別の Operon プロセスが {path} を使用しています。",
                path = path.display()
            )),
            Self::Unavailable(message) => formatter.write_str(message),
        }
    }
}

impl std::error::Error for InstanceLockError {}

/// The lock file a build released under the previous product name holds. That
/// build keeps its own index in its own application-support directory, so
/// nothing else stops it and this one from driving the same tmux sessions from
/// two records at once — the exclusion one shared directory used to give for
/// free. `None` on a Mac that never ran it: an absent directory means no other
/// index to guard, and creating one here would invent a data location.
///
/// `None` for the development install too (change 362): it drives a tmux
/// server of its own, so it has no sessions in common with that build, and
/// holding this lock would stop it from running beside the stable install,
/// which holds the same one.
pub(crate) fn legacy_brand_instance_lock_file() -> Option<PathBuf> {
    if channel() == Channel::Dev {
        return None;
    }
    let directory = legacy_brand_data_directory();
    directory
        .is_dir()
        .then(|| directory.join(".xirp-copy-instance.lock"))
}

/// Every index this launch could race against, held for the process lifetime.
pub(crate) fn acquire_instance_locks(
    store_path: &Path,
) -> std::result::Result<Vec<fs::File>, InstanceLockError> {
    let mut locks = vec![acquire_instance_lock(store_path)?];
    if let Some(path) = legacy_brand_instance_lock_file() {
        locks.push(lock_file_exclusively(&path)?);
    }
    Ok(locks)
}

pub(crate) fn acquire_instance_lock(
    store_path: &Path,
) -> std::result::Result<fs::File, InstanceLockError> {
    let path = instance_lock_file(store_path)
        .map_err(|error| InstanceLockError::Unavailable(error.to_string()))?;
    let parent = path.parent().ok_or_else(|| {
        InstanceLockError::Unavailable(
            tr("インスタンスロックファイルに親ディレクトリがありません").into(),
        )
    })?;
    fs::create_dir_all(parent).map_err(|error| {
        InstanceLockError::Unavailable(tf!(
            "データディレクトリ {p0} を作成できませんでした: {error}",
            error = error,
            p0 = parent.display()
        ))
    })?;
    let mut file = lock_file_exclusively(&path)?;
    record_instance_holder(&mut file);
    Ok(file)
}

pub(crate) fn lock_file_exclusively(
    path: &Path,
) -> std::result::Result<fs::File, InstanceLockError> {
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(path)
        .map_err(|error| {
            InstanceLockError::Unavailable(tf!(
                "インスタンスロック {p0} を開けませんでした: {error}",
                error = error,
                p0 = path.display()
            ))
        })?;
    // SAFETY: `file` owns a valid descriptor for the duration of this call and
    // remains stored in `OperonApp` for the lifetime of the application.
    let result = unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) };
    if result != 0 {
        let error = std::io::Error::last_os_error();
        if error.raw_os_error() == Some(libc::EWOULDBLOCK) {
            return Err(InstanceLockError::AlreadyRunning(path.to_path_buf()));
        }
        return Err(InstanceLockError::Unavailable(tf!(
            "{p0} をロックできませんでした: {error}",
            error = error,
            p0 = path.display()
        )));
    }
    Ok(file)
}

pub(crate) fn load_store(path: &Path) -> Result<Store> {
    if !path.exists() {
        return Ok(Store::default());
    }
    let raw = fs::read(path).with_context(|| format!("reading {}", path.display()))?;
    parse_store_contents(&raw)
}

pub(crate) fn parse_store_contents(raw: &[u8]) -> Result<Store> {
    let store = serde_json::from_slice::<Store>(raw).context(tr("ローカルセッション記録の解析"))?;
    if store.schema_version > STORE_SCHEMA_VERSION {
        return Err(anyhow!(tf!("保存データのスキーマ {schema_version} は、対応スキーマ {STORE_SCHEMA_VERSION} より新しいです", STORE_SCHEMA_VERSION = STORE_SCHEMA_VERSION, schema_version = store.schema_version)));
    }
    Ok(store)
}

pub(crate) fn load_store_safely(path: &Path) -> LoadedStore {
    match load_store(path) {
        Ok(store) => LoadedStore {
            store,
            data_file: path.to_path_buf(),
            notice: None,
        },
        Err(error) => {
            let parent = path.parent().unwrap_or_else(|| Path::new("."));
            let stamp = format!("{}-{}", now(), Uuid::new_v4().simple());
            let corrupt_file = parent.join(format!("store.corrupt-{stamp}.json"));
            match fs::rename(path, &corrupt_file) {
                Ok(()) => LoadedStore {
                    store: Store::default(),
                    data_file: path.to_path_buf(),
                    notice: Some(tf!("保存データを読み取れなかったため、{p0} に保全しました。Operon は空の記録で起動しています。プロジェクトのファイルは変更していません。エラー: {error}", error = error, p0 = corrupt_file.display())),
                },
                Err(rename_error) => {
                    let recovery_file = parent.join(format!("store.recovery-{stamp}.json"));
                    LoadedStore {
                        store: Store::default(),
                        data_file: recovery_file.clone(),
                        notice: Some(tf!("保存データを読み取れず、移動もできなかったため、Operon は上書きしません。新しい変更は {p0} を使います。元のエラー: {error}。保全時のエラー: {rename_error}", error = error, p0 = recovery_file.display(), rename_error = rename_error)),
                    }
                }
            }
        }
    }
}

pub(crate) fn cancellation_intents_file(store_path: &Path) -> PathBuf {
    let name = store_path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("store.json");
    store_path.with_file_name(format!("{name}.pending-cancellations.json"))
}

pub(crate) fn load_cancellation_intents(store_path: &Path) -> Result<Vec<Uuid>> {
    let path = cancellation_intents_file(store_path);
    if !path.exists() {
        return Ok(Vec::new());
    }
    let raw = fs::read_to_string(&path).with_context(|| format!("reading {}", path.display()))?;
    serde_json::from_str(&raw).with_context(|| format!("parsing {}", path.display()))
}

pub(crate) fn save_cancellation_intents(
    store_path: &Path,
    session_ids: &[Uuid],
) -> Result<WriteOutcome> {
    let path = cancellation_intents_file(store_path);
    let encoded = serde_json::to_string_pretty(session_ids)?;
    write_file_atomically(&path, format!("{encoded}\n").as_bytes())
}

pub(crate) fn save_store_then_cancellation_intents(
    store_path: &Path,
    store: &Store,
) -> Result<WriteOutcome> {
    // Do not clear or replace the recovery sidecar until the authoritative
    // store snapshot is durable. If the first write fails, the previous
    // cancellation intent remains available after a restart.
    let store_outcome =
        save_store(store_path, store).context(tr("メインのセッション記録の保存"))?;
    let cancellation_outcome = save_cancellation_intents(store_path, &store.pending_cancellations)
        .context(tr("キャンセル復旧用メタデータの保存"))?;
    Ok(store_outcome.combine(cancellation_outcome))
}

pub(crate) fn save_store(path: &Path, store: &Store) -> Result<WriteOutcome> {
    let encoded = serde_json::to_string_pretty(store)?;
    write_file_atomically(path, format!("{encoded}\n").as_bytes())
}

pub(crate) fn write_file_atomically(path: &Path, contents: &[u8]) -> Result<WriteOutcome> {
    write_file_atomically_with_sync(
        path,
        contents,
        |file| file.sync_all(),
        |directory| directory.sync_all(),
    )
}

/// Write a derived cache/snapshot file atomically with `0600` mode and `0700`
/// parent directory, skipping fsync so frequent background updates do not stall
/// on disk flushes.
pub(crate) fn write_file_atomically_no_sync(path: &Path, contents: &[u8]) -> Result<WriteOutcome> {
    write_file_atomically_with_sync(path, contents, |_| Ok(()), |_| Ok(()))
}

pub(crate) fn write_file_atomically_with_sync(
    path: &Path,
    contents: &[u8],
    sync_file: impl FnOnce(&fs::File) -> std::io::Result<()>,
    sync_directory: impl FnOnce(&fs::File) -> std::io::Result<()>,
) -> Result<WriteOutcome> {
    let parent = path
        .parent()
        .ok_or_else(|| anyhow!(tf!("データファイルに親ディレクトリがありません")))?;
    if !parent.exists() {
        create_private_directory(parent)?;
    }
    let temporary = parent.join(format!(
        ".{}.tmp-{}",
        path.file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("store.json"),
        Uuid::new_v4()
    ));
    let result = (|| {
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let mut file = options.open(&temporary)?;
        file.write_all(contents)?;
        sync_file(&file)?;
        drop(file);
        fs::rename(&temporary, path)?;
        let directory_sync =
            fs::File::open(parent).and_then(|directory| sync_directory(&directory));
        Ok::<WriteOutcome, std::io::Error>(match directory_sync {
            Ok(()) => WriteOutcome::Durable,
            Err(error) => WriteOutcome::CommittedButNotSynced(tf!(
                "コミット後に、格納先ディレクトリ {p0} を同期できませんでした: {error}",
                error = error,
                p0 = parent.display()
            )),
        })
    })();
    match result {
        Ok(outcome) => Ok(outcome),
        Err(error) => {
            let _ = fs::remove_file(&temporary);
            Err(error.into())
        }
    }
}

pub(crate) fn import_legacy_store_if_needed(
    current: &Path,
    legacy: &Path,
) -> Result<MigrationOutcome> {
    import_legacy_store_if_needed_with_writer(current, legacy, write_file_atomically)
}

pub(crate) fn import_legacy_store_if_needed_with_writer(
    current: &Path,
    legacy: &Path,
    mut write: impl FnMut(&Path, &[u8]) -> Result<WriteOutcome>,
) -> Result<MigrationOutcome> {
    if current.exists() || !legacy.exists() {
        return Ok(MigrationOutcome::default());
    }
    let store_bytes = fs::read(legacy).with_context(|| format!("reading {}", legacy.display()))?;
    let parsed_store = match parse_store_contents(&store_bytes) {
        Ok(store) => store,
        Err(error) => {
            let fallback_store = Store::default();
            let fallback = serde_json::to_string_pretty(&fallback_store)? + "\n";
            let current_sidecar = cancellation_intents_file(current);
            let sidecar =
                serde_json::to_string_pretty(&fallback_store.pending_cancellations)? + "\n";
            let sidecar_outcome =
                write(&current_sidecar, sidecar.as_bytes()).with_context(|| {
                    tf!(
                        "{p0} に安全なキャンセル復旧用メタデータを作成",
                        p0 = current_sidecar.display()
                    )
                })?;
            let store_outcome = write(current, fallback.as_bytes())
                .with_context(|| tf!("{p0} に安全な現在の記録を作成", p0 = current.display()))?;
            let write_outcome = sidecar_outcome.combine(store_outcome);
            let durability_retry_needed =
                matches!(write_outcome, WriteOutcome::CommittedButNotSynced(_));
            let durability_notice = match write_outcome {
                WriteOutcome::Durable => String::new(),
                WriteOutcome::CommittedButNotSynced(sync_error) => tf!(" 新しい空の記録は書き込まれましたが、ディスクに保存されたことを確認できませんでした。Operon が自動的に再試行します。エラー: {sync_error}", sync_error = sync_error),
            };
            return Ok(MigrationOutcome {
                notice: Some(tf!("既存のメタデータを取り込めなかったため、{p0} は変更していません。Operon は有効な復旧メタデータを備えた空の記録を作成しました。プロジェクトのファイルは変更していません。エラー: {error}。{durability_notice}", durability_notice = durability_notice, error = error, p0 = legacy.display())),
                durability_retry_needed,
            });
        }
    };

    let legacy_sidecar = cancellation_intents_file(legacy);
    let current_sidecar = cancellation_intents_file(current);
    let mut pending_cancellations = parsed_store.pending_cancellations.clone();
    let mut sidecar_notice = String::new();
    if legacy_sidecar.exists() {
        let sidecar = fs::read(&legacy_sidecar)
            .with_context(|| format!("reading {}", legacy_sidecar.display()))?;
        match serde_json::from_slice::<Vec<Uuid>>(&sidecar) {
            Ok(recovered) => pending_cancellations.extend(recovered),
            Err(error) => {
                sidecar_notice = tf!(" 旧形式のキャンセル用サイドカーが壊れていたため、{p0} は変更していません。Operon はセッション記録から有効な復旧メタデータを再構築しました。エラー: {error}。", error = error, p0 = legacy_sidecar.display());
            }
        }
    }
    let mut seen = HashSet::new();
    pending_cancellations.retain(|session_id| seen.insert(*session_id));
    let encoded_sidecar = serde_json::to_string_pretty(&pending_cancellations)? + "\n";
    let sidecar_outcome =
        write(&current_sidecar, encoded_sidecar.as_bytes()).with_context(|| {
            tf!(
                "{p0} へのキャンセル復旧の取り込み",
                p0 = current_sidecar.display()
            )
        })?;
    let store_outcome =
        write(current, &store_bytes).with_context(|| format!("importing {}", legacy.display()))?;
    let write_outcome = sidecar_outcome.combine(store_outcome);
    let durability_retry_needed = matches!(write_outcome, WriteOutcome::CommittedButNotSynced(_));
    let durability_notice = match write_outcome {
        WriteOutcome::Durable => String::new(),
        WriteOutcome::CommittedButNotSynced(error) => tf!(" 取り込みは書き込まれましたが、ディスクに保存されたことを確認できませんでした。Operon が自動的に再試行します。エラー: {error}", error = error),
    };
    Ok(MigrationOutcome {
        notice: Some(tf!("既存のセッションメタデータを保護された現在の記録に取り込みました。旧形式のスナップショットは {p0} のまま変更していません。{sidecar_notice}{durability_notice}", durability_notice = durability_notice, p0 = legacy.display(), sidecar_notice = sidecar_notice)),
        durability_retry_needed,
    })
}

impl ToolStatus {
    /// Resolving names on PATH answers this in microseconds, so detection runs
    /// inline and cannot report an installed tool as missing.
    pub(crate) fn detect() -> Self {
        Self {
            git: tool_available("git"),
            tmux: tool_available("tmux"),
            codex: tool_available("codex"),
            claude: tool_available("claude"),
            antigravity: tool_available(ANTIGRAVITY_COMMAND),
            opencode: tool_available("opencode"),
            grok: tool_available("grok"),
            gh: tool_available("gh"),
        }
    }

    pub(crate) fn agent_available(&self, agent: &str) -> bool {
        match agent {
            "codex" => self.codex,
            "claude" => self.claude,
            // Keep the old persisted ID while using Antigravity's `agy` CLI.
            "gemini" => self.antigravity,
            "opencode" => self.opencode,
            "grok" => self.grok,
            "custom" => true,
            _ => false,
        }
    }

    /// Names only the tools that are actually absent. Starting a session needs
    /// both tmux and the agent, and a notice that always lists both cannot say
    /// which one to install.
    pub(crate) fn missing_session_tools(&self, provider: CliProvider) -> Vec<&'static str> {
        let mut missing = Vec::new();
        if !self.tmux {
            missing.push("tmux");
        }
        if !self.agent_available(provider.agent()) {
            missing.push(provider.executable());
        }
        missing
    }

    pub(crate) fn available_agent_count(&self) -> usize {
        [
            self.codex,
            self.claude,
            self.antigravity,
            self.opencode,
            self.grok,
        ]
        .into_iter()
        .filter(|available| *available)
        .count()
    }
}

/// A combination of launch options a person named and kept. It stores the
/// pieces — model, mode, effort, flag IDs — rather than the command line those
/// pieces build, so a preset saved today still launches correctly after a CLI
/// renames a flag and `agent_flag_options` is updated to match.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub(crate) struct AgentLaunchPreset {
    pub(crate) id: Uuid,
    pub(crate) agent: String,
    pub(crate) name: String,
    #[serde(default)]
    pub(crate) model: String,
    #[serde(default)]
    pub(crate) mode: String,
    #[serde(default)]
    pub(crate) effort: String,
    #[serde(default)]
    pub(crate) flags: Vec<String>,
}
