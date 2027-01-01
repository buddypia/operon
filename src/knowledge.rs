//! A per-project knowledge base distilled from agent conversations (change 157).
//!
//! A project opts in. Each run reads that project's Claude Code, Codex, and
//! Antigravity conversations past the point the last run reached, ranks their
//! exchanges locally with EmbeddingGemma 2, hands the few that rank highest to
//! the CLI that held the conversation to judge and summarise, and keeps what it
//! returns as short entries — merged with an existing entry when they say the
//! same thing, faded and removed when nobody uses them. Everything lives in one
//! private SQLite file per project under the app data directory, never in the
//! project's working tree: conversations hold secrets.

pub(crate) mod embed;

pub(crate) use embed::*;
pub(crate) mod map;
pub(crate) use map::*;

use crate::*;
use rusqlite::{params, OptionalExtension};

// ---------------------------------------------------------------------------
// Where it lives.

pub(crate) fn knowledge_root() -> PathBuf {
    app_data_directory().join(KNOWLEDGE_DIRECTORY_NAME)
}

pub(crate) fn knowledge_database_path(root: &Path, project_id: Uuid) -> PathBuf {
    root.join(format!("{project_id}.{KNOWLEDGE_DATABASE_EXTENSION}"))
}

pub(crate) fn knowledge_judge_directory(root: &Path) -> PathBuf {
    root.join(KNOWLEDGE_JUDGE_DIRECTORY_NAME)
}

pub(crate) const KNOWLEDGE_DIRECTORY_MODE: u32 = 0o700;
pub(crate) const KNOWLEDGE_FILE_MODE: u32 = 0o600;

fn create_private_knowledge_directory(directory: &Path) -> std::io::Result<()> {
    fs::create_dir_all(directory)?;
    fs::set_permissions(
        directory,
        fs::Permissions::from_mode(KNOWLEDGE_DIRECTORY_MODE),
    )
}

/// Create the database file 0600 before SQLite opens it; SQLite gives the
/// `-wal` and `-shm` files it creates the mode of the database.
fn create_private_knowledge_file(path: &Path) -> std::io::Result<()> {
    OpenOptions::new()
        .create(true)
        .append(true)
        .mode(KNOWLEDGE_FILE_MODE)
        .open(path)?;
    fs::set_permissions(path, fs::Permissions::from_mode(KNOWLEDGE_FILE_MODE))
}

// ---------------------------------------------------------------------------
// What an entry is.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum KnowledgeKind {
    Decision,
    Cause,
    Procedure,
    Pitfall,
    Fact,
}

impl KnowledgeKind {
    pub(crate) const ALL: [Self; 5] = [
        Self::Decision,
        Self::Cause,
        Self::Procedure,
        Self::Pitfall,
        Self::Fact,
    ];

    /// The word the judge answers with and the database stores.
    pub(crate) fn key(self) -> &'static str {
        match self {
            Self::Decision => "decision",
            Self::Cause => "cause",
            Self::Procedure => "procedure",
            Self::Pitfall => "pitfall",
            Self::Fact => "fact",
        }
    }

    pub(crate) fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.key() == key)
    }

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Decision => tr("決定"),
            Self::Cause => tr("原因"),
            Self::Procedure => tr("手順"),
            Self::Pitfall => tr("注意"),
            Self::Fact => tr("事実"),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct KnowledgeSource {
    pub(crate) provider: CliProvider,
    pub(crate) session_id: String,
    pub(crate) transcript_path: PathBuf,
    pub(crate) exchange_index: usize,
    pub(crate) recorded_at: u64,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct KnowledgeEntry {
    pub(crate) id: i64,
    pub(crate) kind: KnowledgeKind,
    pub(crate) title: String,
    pub(crate) body: String,
    pub(crate) created_at: u64,
    pub(crate) reinforced_at: u64,
    pub(crate) referenced_at: u64,
    pub(crate) reference_count: u32,
    pub(crate) recurrences: u32,
    pub(crate) pinned: bool,
    /// The conversation it came from confirmed it: a test or command output
    /// showed it, or the person said so (change 256).
    pub(crate) verified: bool,
    pub(crate) sources: Vec<KnowledgeSource>,
}

impl KnowledgeEntry {
    pub(crate) fn freshness(&self, now: u64) -> f64 {
        freshness(
            self.created_at
                .max(self.reinforced_at)
                .max(self.referenced_at),
            self.reference_count,
            self.recurrences,
            now,
        )
    }
}

/// `exp(−Δt / τ)` with `τ = 30 days × (1 + ln(1 + references + recurrences))`:
/// an entry nobody uses is gone below 0.10 after 69 days; each use stretches
/// how long the next quiet spell may last.
pub(crate) fn freshness(last_used: u64, reference_count: u32, recurrences: u32, now: u64) -> f64 {
    let days = now.saturating_sub(last_used) as f64 / 86_400.0;
    let uses = f64::from(reference_count) + f64::from(recurrences);
    let tau = KNOWLEDGE_TAU_DAYS * (1.0 + (1.0 + uses).ln());
    (-days / tau).exp()
}

/// What a person and an agent read for an entry's `verified` (change 256).
pub(crate) fn verified_label(verified: bool) -> &'static str {
    if verified {
        tr("検証済み")
    } else {
        tr("未確認")
    }
}

pub(crate) fn provider_key(provider: CliProvider) -> &'static str {
    provider.agent()
}

pub(crate) fn provider_from_key(key: &str) -> Option<CliProvider> {
    [
        CliProvider::Claude,
        CliProvider::Codex,
        CliProvider::Gemini,
        CliProvider::OpenCode,
        CliProvider::Grok,
    ]
    .into_iter()
    .find(|provider| provider.agent() == key)
}

// ---------------------------------------------------------------------------
// The database.

/// What a conversation's row says about whether the next run reads it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ConversationState {
    Pending,
    TooLarge,
    Unreadable,
    Failed,
}

impl ConversationState {
    fn key(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::TooLarge => "too-large",
            Self::Unreadable => "unreadable",
            Self::Failed => "failed",
        }
    }

    fn from_key(key: &str) -> Self {
        match key {
            "too-large" => Self::TooLarge,
            "unreadable" => Self::Unreadable,
            "failed" => Self::Failed,
            _ => Self::Pending,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ConversationRow {
    pub(crate) provider: CliProvider,
    pub(crate) session_id: String,
    pub(crate) transcript_path: PathBuf,
    pub(crate) mtime: u64,
    pub(crate) size: u64,
    pub(crate) cursor: usize,
    pub(crate) state: ConversationState,
    pub(crate) attempts: u32,
    pub(crate) processed_at: u64,
    pub(crate) paused_at: Option<u64>,
    pub(crate) title: Option<String>,
    pub(crate) indexed: bool,
}

const KNOWLEDGE_SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS entries (
    id INTEGER PRIMARY KEY,
    kind TEXT NOT NULL,
    title TEXT NOT NULL,
    body TEXT NOT NULL,
    created_at INTEGER NOT NULL,
    reinforced_at INTEGER NOT NULL,
    referenced_at INTEGER NOT NULL,
    reference_count INTEGER NOT NULL DEFAULT 0,
    recurrences INTEGER NOT NULL DEFAULT 0,
    pinned INTEGER NOT NULL DEFAULT 0,
    verified INTEGER NOT NULL DEFAULT 0,
    vector BLOB NOT NULL
);
CREATE TABLE IF NOT EXISTS sources (
    id INTEGER PRIMARY KEY,
    entry_id INTEGER NOT NULL REFERENCES entries(id) ON DELETE CASCADE,
    provider TEXT NOT NULL,
    session_id TEXT NOT NULL,
    transcript_path TEXT NOT NULL,
    exchange_index INTEGER NOT NULL,
    recorded_at INTEGER NOT NULL,
    text TEXT NOT NULL,
    vector BLOB NOT NULL
);
CREATE INDEX IF NOT EXISTS sources_by_entry ON sources(entry_id);
CREATE TABLE IF NOT EXISTS sessions (
    provider TEXT NOT NULL,
    session_id TEXT NOT NULL,
    transcript_path TEXT NOT NULL,
    mtime INTEGER NOT NULL,
    size INTEGER NOT NULL,
    cursor INTEGER NOT NULL DEFAULT 0,
    state TEXT NOT NULL DEFAULT 'pending',
    attempts INTEGER NOT NULL DEFAULT 0,
    processed_at INTEGER NOT NULL DEFAULT 0,
    paused_at INTEGER,
    title TEXT,
    text TEXT,
    vector BLOB,
    PRIMARY KEY (provider, session_id)
);
CREATE INDEX IF NOT EXISTS idx_sessions_state ON sessions(state);
CREATE INDEX IF NOT EXISTS idx_sessions_vector ON sessions(provider, session_id) WHERE vector IS NOT NULL;
CREATE TABLE IF NOT EXISTS judge_calls (day INTEGER PRIMARY KEY, count INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS layout (
    entry_id INTEGER PRIMARY KEY REFERENCES entries(id) ON DELETE CASCADE,
    x REAL NOT NULL,
    y REAL NOT NULL,
    vector_hash INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS promotions (
    entry_id INTEGER PRIMARY KEY REFERENCES entries(id) ON DELETE CASCADE,
    state TEXT NOT NULL,
    target TEXT,
    updated_at INTEGER NOT NULL
);
";

/// Where the map put an entry, and the fingerprint of the vector it was placed
/// by (change 171). Derived data: losing it costs a fresh layout, nothing else.
/// Additive to schema 1: a 157 build never reads the table, and its `DELETE
/// FROM entries` still cascades into it, since every connection enables
/// foreign keys — so the version is not raised.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct SavedPosition {
    pub(crate) entry_id: i64,
    pub(crate) x: f32,
    pub(crate) y: f32,
    pub(crate) vector_hash: u64,
}

/// Whether a judged entry may be added while `pinned` entries are pinned: a
/// base whose every slot is pinned only reinforces (Req 15).
pub(crate) fn may_add_entries(pinned: usize) -> bool {
    pinned < KNOWLEDGE_MAX_ENTRIES
}

fn entries_have_verified(connection: &rusqlite::Connection) -> rusqlite::Result<bool> {
    connection
        .query_row(
            "SELECT COUNT(*) FROM pragma_table_info('entries') WHERE name = 'verified'",
            [],
            |row| row.get::<_, i64>(0),
        )
        .map(|count| count > 0)
}

/// Add `entries.verified` to a database made before change 256. Additive, like
/// the `layout` table of change 171: a 157 build names its columns in every
/// `SELECT` and `INSERT`, so it ignores this one and its inserts take the
/// default — the schema version is not raised. The GUI's run and an agent's
/// `knowledge search` may both find the column missing on one old file; the
/// `ALTER` that loses fails, and the column being there afterwards is success.
pub(crate) fn add_verified_column(connection: &rusqlite::Connection) -> Result<()> {
    match connection
        .execute_batch("ALTER TABLE entries ADD COLUMN verified INTEGER NOT NULL DEFAULT 0")
    {
        Ok(()) => Ok(()),
        Err(_) if entries_have_verified(connection).unwrap_or(false) => Ok(()),
        Err(error) => Err(sql_error(error)),
    }
}

/// Cached contiguous `f32` embedding matrix for `entries`, validated by
/// `(PRAGMA data_version, PRAGMA schema_version, total_changes())` when the
/// connection is in autocommit mode so any local or cross-connection write
/// invalidates it immediately.
struct CachedEntriesVectors {
    all_ids: Vec<i64>,
    all_flat: Vec<f32>,
    unpinned_ids: Vec<i64>,
    unpinned_flat: Vec<f32>,
}

struct CachedSessionsVectors {
    rowids: Vec<i64>,
    flat: Vec<f32>,
}

struct CachedEntryVectors {
    version: (i64, i64, i64),
    entries: Arc<CachedEntriesVectors>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct DbFileIdentity {
    dev: u64,
    ino: u64,
    created_nanos: u128,
}

fn db_file_identity(path: &Path) -> Option<DbFileIdentity> {
    use std::os::unix::fs::MetadataExt;
    let metadata = fs::metadata(path).ok()?;
    let created_nanos = metadata
        .created()
        .ok()
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |duration| duration.as_nanos());
    Some(DbFileIdentity {
        dev: metadata.dev(),
        ino: metadata.ino(),
        created_nanos,
    })
}

const VERIFIED_SCHEMA_CACHE_MAX: usize = 64;
static VERIFIED_SCHEMA_CACHE: std::sync::LazyLock<
    std::sync::Mutex<Vec<(DbFileIdentity, i64, i64)>>,
> = std::sync::LazyLock::new(|| std::sync::Mutex::new(Vec::new()));

fn schema_already_verified(
    identity: DbFileIdentity,
    sqlite_schema_version: i64,
    user_version: i64,
) -> bool {
    let guard = VERIFIED_SCHEMA_CACHE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    guard
        .iter()
        .any(|&(id, sv, uv)| id == identity && sv == sqlite_schema_version && uv == user_version)
}

fn record_schema_verified(identity: DbFileIdentity, sqlite_schema_version: i64, user_version: i64) {
    let mut guard = VERIFIED_SCHEMA_CACHE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    guard.retain(|&(id, _, _)| id != identity);
    if guard.len() >= VERIFIED_SCHEMA_CACHE_MAX {
        guard.remove(0);
    }
    guard.push((identity, sqlite_schema_version, user_version));
}

const READ_POOL_MAX_ENTRIES: usize = 32;

struct PooledReadDb {
    identity: DbFileIdentity,
    connection: rusqlite::Connection,
    version: (i64, i64),
    meta_loaded: bool,
    schema_version_ok: bool,
    enabled: bool,
    model_matches: bool,
    entries: Option<Arc<CachedEntriesVectors>>,
    sessions: Option<Arc<CachedSessionsVectors>>,
}

struct ReadPoolEntry {
    path: PathBuf,
    last_used: u64,
    db: Arc<std::sync::Mutex<PooledReadDb>>,
}

struct ReadDbPool {
    next_seq: u64,
    entries: Vec<ReadPoolEntry>,
}

static READ_DB_POOL: std::sync::LazyLock<std::sync::Mutex<ReadDbPool>> =
    std::sync::LazyLock::new(|| {
        std::sync::Mutex::new(ReadDbPool {
            next_seq: 0,
            entries: Vec::new(),
        })
    });

fn read_pool_version(connection: &rusqlite::Connection) -> rusqlite::Result<(i64, i64)> {
    let data_version: i64 = connection
        .prepare_cached("PRAGMA data_version")?
        .query_row([], |row| row.get(0))?;
    let schema_version: i64 = connection
        .prepare_cached("PRAGMA schema_version")?
        .query_row([], |row| row.get(0))?;
    Ok((data_version, schema_version))
}

fn load_entries_vectors(
    connection: &rusqlite::Connection,
) -> rusqlite::Result<CachedEntriesVectors> {
    let mut all_ids = Vec::new();
    let mut all_flat = Vec::new();
    let mut unpinned_ids = Vec::new();
    let mut unpinned_flat = Vec::new();
    let mut statement =
        connection.prepare_cached("SELECT id, pinned, vector FROM entries ORDER BY id")?;
    let mut rows = statement.query([])?;
    while let Some(row) = rows.next()? {
        let id: i64 = row.get(0)?;
        let pinned = row.get::<_, i64>(1)? != 0;
        let blob = row
            .get_ref(2)
            .and_then(|value| value.as_blob().map_err(rusqlite::Error::from))?;
        if blob.len() != EMBEDDING_DIMENSIONS * 4 {
            continue;
        }
        all_ids.push(id);
        let start = all_flat.len();
        all_flat.reserve(EMBEDDING_DIMENSIONS);
        for bytes in blob.as_chunks::<4>().0 {
            all_flat.push(f32::from_le_bytes(*bytes));
        }
        if !pinned {
            unpinned_ids.push(id);
            unpinned_flat.extend_from_slice(&all_flat[start..]);
        }
    }
    Ok(CachedEntriesVectors {
        all_ids,
        all_flat,
        unpinned_ids,
        unpinned_flat,
    })
}

fn load_sessions_vectors(
    connection: &rusqlite::Connection,
) -> rusqlite::Result<CachedSessionsVectors> {
    let mut rowids = Vec::new();
    let mut flat = Vec::new();
    let mut statement =
        connection.prepare_cached("SELECT rowid, vector FROM sessions WHERE vector IS NOT NULL")?;
    let mut rows = statement.query([])?;
    while let Some(row) = rows.next()? {
        let rowid: i64 = row.get(0)?;
        let blob = row
            .get_ref(1)
            .and_then(|value| value.as_blob().map_err(rusqlite::Error::from))?;
        if blob.len() != EMBEDDING_DIMENSIONS * 4 {
            continue;
        }
        rowids.push(rowid);
        flat.reserve(EMBEDDING_DIMENSIONS);
        for bytes in blob.as_chunks::<4>().0 {
            flat.push(f32::from_le_bytes(*bytes));
        }
    }
    Ok(CachedSessionsVectors { rowids, flat })
}

impl PooledReadDb {
    fn open(path: &Path, identity: DbFileIdentity) -> rusqlite::Result<Self> {
        let flags =
            rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX;
        let connection = rusqlite::Connection::open_with_flags(path, flags)?;
        connection.busy_timeout(Duration::from_secs(2))?;
        Ok(Self {
            identity,
            connection,
            version: (-1, -1),
            meta_loaded: false,
            schema_version_ok: false,
            enabled: false,
            model_matches: false,
            entries: None,
            sessions: None,
        })
    }

    fn refresh_meta_in_txn(&mut self) -> rusqlite::Result<()> {
        let mut statement = self.connection.prepare_cached(
            "SELECT key, value FROM meta WHERE key IN ('schema_version', 'enabled', 'model')",
        )?;
        let mut rows = statement.query([])?;
        let mut schema_version: Option<String> = None;
        let mut enabled: Option<String> = None;
        let mut model: Option<String> = None;
        while let Some(row) = rows.next()? {
            let key = row.get_ref(0)?.as_str()?;
            let value = row.get_ref(1)?.as_str()?;
            match key {
                "schema_version" => schema_version = Some(value.to_owned()),
                "enabled" => enabled = Some(value.to_owned()),
                "model" => model = Some(value.to_owned()),
                _ => {}
            }
        }
        self.schema_version_ok = schema_version
            .as_deref()
            .is_none_or(|v| v.parse::<u32>().unwrap_or(u32::MAX) <= KNOWLEDGE_SCHEMA_VERSION);
        self.enabled = enabled.as_deref() == Some("1");
        self.model_matches = model.as_deref() == Some(EMBEDDING_MODEL_ID);
        self.meta_loaded = true;
        Ok(())
    }

    fn entry_vectors(&mut self) -> rusqlite::Result<Arc<CachedEntriesVectors>> {
        let current = read_pool_version(&self.connection)?;
        if current == self.version && self.meta_loaded {
            if let Some(entries) = &self.entries {
                return Ok(Arc::clone(entries));
            }
        } else {
            self.entries = None;
            self.sessions = None;
            self.meta_loaded = false;
        }
        self.connection.execute_batch("BEGIN")?;
        let res = (|| -> rusqlite::Result<Arc<CachedEntriesVectors>> {
            let snapshot_ver = read_pool_version(&self.connection)?;
            if snapshot_ver != self.version || !self.meta_loaded {
                self.refresh_meta_in_txn()?;
                self.sessions = None;
            }
            let loaded = Arc::new(load_entries_vectors(&self.connection)?);
            self.version = snapshot_ver;
            self.entries = Some(Arc::clone(&loaded));
            Ok(loaded)
        })();
        match res {
            Ok(loaded) => {
                self.connection.execute_batch("COMMIT")?;
                Ok(loaded)
            }
            Err(error) => {
                let _ = self.connection.execute_batch("ROLLBACK");
                Err(error)
            }
        }
    }

    fn session_vectors(
        &mut self,
    ) -> rusqlite::Result<(bool, bool, bool, Arc<CachedSessionsVectors>)> {
        let current = read_pool_version(&self.connection)?;
        if current == self.version && self.meta_loaded {
            if let Some(sessions) = &self.sessions {
                return Ok((
                    self.schema_version_ok,
                    self.enabled,
                    self.model_matches,
                    Arc::clone(sessions),
                ));
            }
        } else {
            self.entries = None;
            self.sessions = None;
            self.meta_loaded = false;
        }
        self.connection.execute_batch("BEGIN")?;
        let res = (|| -> rusqlite::Result<(bool, bool, bool, Arc<CachedSessionsVectors>)> {
            let snapshot_ver = read_pool_version(&self.connection)?;
            if snapshot_ver != self.version || !self.meta_loaded {
                self.refresh_meta_in_txn()?;
                self.entries = None;
            }
            let loaded = if self.schema_version_ok && self.enabled && self.model_matches {
                Arc::new(load_sessions_vectors(&self.connection)?)
            } else {
                Arc::new(CachedSessionsVectors {
                    rowids: Vec::new(),
                    flat: Vec::new(),
                })
            };
            self.version = snapshot_ver;
            self.sessions = Some(Arc::clone(&loaded));
            Ok((
                self.schema_version_ok,
                self.enabled,
                self.model_matches,
                loaded,
            ))
        })();
        match res {
            Ok(out) => {
                self.connection.execute_batch("COMMIT")?;
                Ok(out)
            }
            Err(error) => {
                let _ = self.connection.execute_batch("ROLLBACK");
                Err(error)
            }
        }
    }
}

fn pooled_read_db(path: &Path) -> Option<Arc<std::sync::Mutex<PooledReadDb>>> {
    let identity = db_file_identity(path)?;
    {
        let mut pool = READ_DB_POOL
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let next_seq = pool.next_seq.wrapping_add(1);
        pool.next_seq = next_seq;
        if let Some(idx) = pool.entries.iter().position(|entry| entry.path == path) {
            let matches = {
                let guard = pool.entries[idx]
                    .db
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                guard.identity == identity
            };
            if matches {
                pool.entries[idx].last_used = next_seq;
                return Some(Arc::clone(&pool.entries[idx].db));
            }
            pool.entries.remove(idx);
        }
    }
    let opened = PooledReadDb::open(path, identity).ok()?;
    let db_arc = Arc::new(std::sync::Mutex::new(opened));
    let mut pool = READ_DB_POOL
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let next_seq = pool.next_seq.wrapping_add(1);
    pool.next_seq = next_seq;
    if let Some(idx) = pool.entries.iter().position(|entry| entry.path == path) {
        let matches = {
            let guard = pool.entries[idx]
                .db
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            guard.identity == identity
        };
        if matches {
            pool.entries[idx].last_used = next_seq;
            return Some(Arc::clone(&pool.entries[idx].db));
        }
        pool.entries.remove(idx);
    }
    if pool.entries.len() >= READ_POOL_MAX_ENTRIES {
        if let Some((oldest_idx, _)) = pool
            .entries
            .iter()
            .enumerate()
            .min_by_key(|(_, entry)| entry.last_used)
        {
            pool.entries.remove(oldest_idx);
        }
    }
    pool.entries.push(ReadPoolEntry {
        path: path.to_path_buf(),
        last_used: next_seq,
        db: Arc::clone(&db_arc),
    });
    Some(db_arc)
}

pub(crate) struct KnowledgeDatabase {
    connection: rusqlite::Connection,
    vector_cache: std::cell::RefCell<Option<CachedEntryVectors>>,
}

fn sql_error(error: rusqlite::Error) -> anyhow::Error {
    anyhow!(tf!(
        "ナレッジのデータベースを読み書きできませんでした: {error}",
        error = error
    ))
}

const KNOWLEDGE_USER_VERSION_VERIFIED: i64 = 1;

fn file_is_wal(path: &Path) -> bool {
    let Ok(mut file) = fs::File::open(path) else {
        return false;
    };
    let mut header = [0u8; 20];
    file.read_exact(&mut header).is_ok() && header[18] == 2 && header[19] == 2
}

impl KnowledgeDatabase {
    /// Open (creating when absent) one project's database. A database written
    /// by a newer Operon is refused rather than read by rules it predates.
    pub(crate) fn open(path: &Path) -> Result<Self> {
        let existed = path.is_file();
        if !existed {
            if let Some(directory) = path.parent() {
                create_private_knowledge_directory(directory)?;
            }
            create_private_knowledge_file(path)?;
        }
        let is_wal = existed && file_is_wal(path);
        let connection = rusqlite::Connection::open(path).map_err(sql_error)?;
        connection
            .busy_timeout(Duration::from_secs(2))
            .map_err(sql_error)?;
        // The GUI's runs and the agents' `knowledge search` open one file.
        if !is_wal {
            let _: String = connection
                .query_row("PRAGMA journal_mode=WAL", [], |row| row.get(0))
                .map_err(sql_error)?;
        }
        if is_wal {
            connection
                .execute_batch(
                    "PRAGMA synchronous=NORMAL;
                     PRAGMA foreign_keys=ON;
                     PRAGMA temp_store=MEMORY;",
                )
                .map_err(sql_error)?;
        } else {
            connection
                .execute_batch(
                    "PRAGMA synchronous=NORMAL;
                     PRAGMA foreign_keys=ON;
                     PRAGMA temp_store=MEMORY;
                     PRAGMA cache_size=-16000;
                     PRAGMA mmap_size=67108864;",
                )
                .map_err(sql_error)?;
        }
        let identity = existed.then(|| db_file_identity(path)).flatten();
        let (sqlite_schema_version, user_version): (i64, i64) = connection
            .query_row(
                "SELECT (SELECT schema_version FROM pragma_schema_version),
                        (SELECT user_version FROM pragma_user_version)",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .map_err(sql_error)?;
        let already_verified = is_wal
            && identity.is_some_and(|id| {
                user_version >= KNOWLEDGE_USER_VERSION_VERIFIED
                    && schema_already_verified(id, sqlite_schema_version, user_version)
            });
        if !already_verified {
            connection
                .execute_batch(KNOWLEDGE_SCHEMA)
                .map_err(sql_error)?;
            if user_version < KNOWLEDGE_USER_VERSION_VERIFIED {
                if !entries_have_verified(&connection).map_err(sql_error)? {
                    add_verified_column(&connection)?;
                }
                connection
                    .execute_batch("PRAGMA user_version = 1;")
                    .map_err(sql_error)?;
            }
            connection
                .execute_batch(
                    "CREATE INDEX IF NOT EXISTS entries_brief ON entries(
                        id, kind, title, created_at, reinforced_at, referenced_at,
                        reference_count, recurrences, pinned, verified
                    );",
                )
                .map_err(sql_error)?;
            if let Some(id) = db_file_identity(path) {
                let sv: i64 = connection
                    .query_row("PRAGMA schema_version", [], |row| row.get(0))
                    .map_err(sql_error)?;
                let uv: i64 = connection
                    .query_row("PRAGMA user_version", [], |row| row.get(0))
                    .map_err(sql_error)?;
                if uv >= KNOWLEDGE_USER_VERSION_VERIFIED {
                    record_schema_verified(id, sv, uv);
                }
            }
        }
        let database = Self {
            connection,
            vector_cache: std::cell::RefCell::new(None),
        };
        let (schema_version, model) = {
            let mut statement = database
                .connection
                .prepare_cached(
                    "SELECT key, value FROM meta WHERE key IN ('schema_version', 'model')",
                )
                .map_err(sql_error)?;
            let mut rows = statement.query([]).map_err(sql_error)?;
            let mut sv: Option<String> = None;
            let mut md: Option<String> = None;
            while let Some(row) = rows.next().map_err(sql_error)? {
                let key = row
                    .get_ref(0)
                    .and_then(|v| v.as_str().map_err(rusqlite::Error::from))
                    .map_err(sql_error)?;
                let value = row
                    .get_ref(1)
                    .and_then(|v| v.as_str().map_err(rusqlite::Error::from))
                    .map_err(sql_error)?;
                match key {
                    "schema_version" => sv = Some(value.to_owned()),
                    "model" => md = Some(value.to_owned()),
                    _ => {}
                }
            }
            (sv, md)
        };
        match schema_version {
            None => database.set_meta("schema_version", &KNOWLEDGE_SCHEMA_VERSION.to_string())?,
            Some(version)
                if version.parse::<u32>().unwrap_or(u32::MAX) > KNOWLEDGE_SCHEMA_VERSION =>
            {
                return Err(anyhow!(tr(
                    "このナレッジは新しい Operon で作られています。Operon を更新してください。"
                )));
            }
            Some(_) => {}
        }
        if model.is_none() {
            database.set_meta("model", EMBEDDING_MODEL_ID)?;
            database.set_meta("dimensions", &EMBEDDING_DIMENSIONS.to_string())?;
        }
        Ok(database)
    }

    /// Open only when the file is already there: reading a project's knowledge
    /// must not create a database for a project that never opted in.
    pub(crate) fn open_existing(path: &Path) -> Result<Option<Self>> {
        if !path.is_file() {
            return Ok(None);
        }
        Self::open(path).map(Some)
    }

    pub(crate) fn meta(&self, key: &str) -> Result<Option<String>> {
        let mut statement = self
            .connection
            .prepare_cached("SELECT value FROM meta WHERE key = ?1")
            .map_err(sql_error)?;
        statement
            .query_row(params![key], |row| row.get(0))
            .optional()
            .map_err(sql_error)
    }

    pub(crate) fn set_meta(&self, key: &str, value: &str) -> Result<()> {
        let mut statement = self
            .connection
            .prepare_cached(
                "INSERT INTO meta (key, value) VALUES (?1, ?2)
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            )
            .map_err(sql_error)?;
        statement
            .execute(params![key, value])
            .map(|_| ())
            .map_err(sql_error)
    }

    fn delete_meta(&self, key: &str) -> Result<()> {
        self.connection
            .prepare_cached("DELETE FROM meta WHERE key = ?1")
            .map_err(sql_error)?
            .execute(params![key])
            .map(|_| ())
            .map_err(sql_error)
    }

    pub(crate) fn enabled(&self) -> Result<bool> {
        Ok(self.meta("enabled")?.as_deref() == Some("1"))
    }

    pub(crate) fn set_enabled(&self, enabled: bool) -> Result<()> {
        self.set_meta("enabled", if enabled { "1" } else { "0" })
    }

    pub(crate) fn model_matches(&self) -> Result<bool> {
        Ok(self.meta("model")?.as_deref() == Some(EMBEDDING_MODEL_ID))
    }

    pub(crate) fn entry_count(&self) -> Result<usize> {
        self.count("SELECT COUNT(*) FROM entries")
    }

    /// Lets a test write what another model or an older run left behind.
    #[cfg(test)]
    pub(crate) fn connection_for_tests(&self) -> &rusqlite::Connection {
        &self.connection
    }

    pub(crate) fn pinned_count(&self) -> Result<usize> {
        self.count("SELECT COUNT(*) FROM entries WHERE pinned = 1")
    }

    pub(crate) fn failed_count(&self) -> Result<usize> {
        self.count("SELECT COUNT(*) FROM sessions WHERE state = 'failed'")
    }

    fn count(&self, query: &str) -> Result<usize> {
        self.connection
            .query_row(query, [], |row| row.get::<_, i64>(0))
            .map(|count| count.max(0) as usize)
            .map_err(sql_error)
    }

    pub(crate) fn judge_calls_on(&self, day: u64) -> Result<u32> {
        self.connection
            .prepare_cached("SELECT count FROM judge_calls WHERE day = ?1")
            .map_err(sql_error)?
            .query_row(params![day as i64], |row| row.get::<_, i64>(0))
            .optional()
            .map(|count| count.unwrap_or(0).max(0) as u32)
            .map_err(sql_error)
    }

    pub(crate) fn record_judge_call(&self, day: u64) -> Result<()> {
        self.connection
            .prepare_cached(
                "INSERT INTO judge_calls (day, count) VALUES (?1, 1)
                 ON CONFLICT(day) DO UPDATE SET count = count + 1",
            )
            .map_err(sql_error)?
            .execute(params![day as i64])
            .map(|_| ())
            .map_err(sql_error)
    }

    pub(crate) fn entries(&self) -> Result<Vec<KnowledgeEntry>> {
        let mut statement = self
            .connection
            .prepare_cached(
                "SELECT id, kind, title, body, created_at, reinforced_at, referenced_at,
                        reference_count, recurrences, pinned, verified
                 FROM entries ORDER BY id",
            )
            .map_err(sql_error)?;
        let rows = statement
            .query_map([], |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, i64>(4)?,
                    row.get::<_, i64>(5)?,
                    row.get::<_, i64>(6)?,
                    row.get::<_, i64>(7)?,
                    row.get::<_, i64>(8)?,
                    row.get::<_, i64>(9)?,
                    row.get::<_, i64>(10)?,
                ))
            })
            .map_err(sql_error)?
            .collect::<rusqlite::Result<Vec<_>>>()
            .map_err(sql_error)?;
        let mut sources = self.sources()?;
        Ok(rows
            .into_iter()
            .map(
                |(
                    id,
                    kind,
                    title,
                    body,
                    created,
                    reinforced,
                    referenced,
                    references,
                    recurrences,
                    pinned,
                    verified,
                )| {
                    KnowledgeEntry {
                        id,
                        kind: KnowledgeKind::from_key(&kind).unwrap_or(KnowledgeKind::Fact),
                        title,
                        body,
                        created_at: created.max(0) as u64,
                        reinforced_at: reinforced.max(0) as u64,
                        referenced_at: referenced.max(0) as u64,
                        reference_count: references.max(0) as u32,
                        recurrences: recurrences.max(0) as u32,
                        pinned: pinned != 0,
                        verified: verified != 0,
                        sources: sources.remove(&id).unwrap_or_default(),
                    }
                },
            )
            .collect())
    }

    fn sources(&self) -> Result<HashMap<i64, Vec<KnowledgeSource>>> {
        let mut statement = self
            .connection
            .prepare_cached(
                "SELECT entry_id, provider, session_id, transcript_path, exchange_index, recorded_at
                 FROM sources ORDER BY id",
            )
            .map_err(sql_error)?;
        let rows = statement
            .query_map([], |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, i64>(4)?,
                    row.get::<_, i64>(5)?,
                ))
            })
            .map_err(sql_error)?
            .collect::<rusqlite::Result<Vec<_>>>()
            .map_err(sql_error)?;
        let mut by_entry: HashMap<i64, Vec<KnowledgeSource>> = HashMap::new();
        for (entry, provider, session_id, path, exchange, recorded) in rows {
            let Some(provider) = provider_from_key(&provider) else {
                continue;
            };
            by_entry.entry(entry).or_default().push(KnowledgeSource {
                provider,
                session_id,
                transcript_path: PathBuf::from(path),
                exchange_index: exchange.max(0) as usize,
                recorded_at: recorded.max(0) as u64,
            });
        }
        Ok(by_entry)
    }

    #[cfg_attr(test, allow(dead_code))]
    pub(crate) fn entries_by_ids(&self, ids: &[i64]) -> Result<HashMap<i64, KnowledgeEntry>> {
        const ENTRY_BATCH_SQL: &str =
            "SELECT id, kind, title, body, created_at, reinforced_at, referenced_at,
                    reference_count, recurrences, pinned, verified
             FROM entries
             WHERE id IN (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16)";
        const SOURCE_BATCH_SQL: &str =
            "SELECT entry_id, provider, session_id, transcript_path, exchange_index, recorded_at
             FROM sources
             WHERE entry_id IN (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16)
             ORDER BY id";

        let mut map: HashMap<i64, KnowledgeEntry> = HashMap::with_capacity(ids.len());
        if ids.is_empty() {
            return Ok(map);
        }
        let mut entry_stmt = self
            .connection
            .prepare_cached(ENTRY_BATCH_SQL)
            .map_err(sql_error)?;
        let mut source_stmt = self
            .connection
            .prepare_cached(SOURCE_BATCH_SQL)
            .map_err(sql_error)?;

        let mut flush_batch = |batch: &[i64; 16]| -> Result<()> {
            let params = params![
                batch[0], batch[1], batch[2], batch[3], batch[4], batch[5], batch[6], batch[7],
                batch[8], batch[9], batch[10], batch[11], batch[12], batch[13], batch[14],
                batch[15]
            ];
            let mut rows = entry_stmt.query(params).map_err(sql_error)?;
            while let Some(row) = rows.next().map_err(sql_error)? {
                let id: i64 = row.get(0).map_err(sql_error)?;
                let kind: String = row.get(1).map_err(sql_error)?;
                let title: String = row.get(2).map_err(sql_error)?;
                let body: String = row.get(3).map_err(sql_error)?;
                let created: i64 = row.get(4).map_err(sql_error)?;
                let reinforced: i64 = row.get(5).map_err(sql_error)?;
                let referenced: i64 = row.get(6).map_err(sql_error)?;
                let references: i64 = row.get(7).map_err(sql_error)?;
                let recurrences: i64 = row.get(8).map_err(sql_error)?;
                let pinned: i64 = row.get(9).map_err(sql_error)?;
                let verified: i64 = row.get(10).map_err(sql_error)?;
                map.insert(
                    id,
                    KnowledgeEntry {
                        id,
                        kind: KnowledgeKind::from_key(&kind).unwrap_or(KnowledgeKind::Fact),
                        title,
                        body,
                        created_at: created.max(0) as u64,
                        reinforced_at: reinforced.max(0) as u64,
                        referenced_at: referenced.max(0) as u64,
                        reference_count: references.max(0) as u32,
                        recurrences: recurrences.max(0) as u32,
                        pinned: pinned != 0,
                        verified: verified != 0,
                        sources: Vec::new(),
                    },
                );
            }
            drop(rows);

            let mut srows = source_stmt.query(params).map_err(sql_error)?;
            while let Some(row) = srows.next().map_err(sql_error)? {
                let entry_id: i64 = row.get(0).map_err(sql_error)?;
                let provider: String = row.get(1).map_err(sql_error)?;
                let Some(provider) = provider_from_key(&provider) else {
                    continue;
                };
                let session_id: String = row.get(2).map_err(sql_error)?;
                let path: String = row.get(3).map_err(sql_error)?;
                let exchange: i64 = row.get(4).map_err(sql_error)?;
                let recorded: i64 = row.get(5).map_err(sql_error)?;
                if let Some(entry) = map.get_mut(&entry_id) {
                    entry.sources.push(KnowledgeSource {
                        provider,
                        session_id,
                        transcript_path: PathBuf::from(path),
                        exchange_index: exchange.max(0) as usize,
                        recorded_at: recorded.max(0) as u64,
                    });
                }
            }
            Ok(())
        };

        let mut seen: HashSet<i64> = HashSet::with_capacity(ids.len());
        let mut batch = [0i64; 16];
        let mut len = 0usize;
        for &id in ids {
            if !seen.insert(id) {
                continue;
            }
            batch[len] = id;
            len += 1;
            if len == 16 {
                flush_batch(&batch)?;
                len = 0;
            }
        }
        if len > 0 {
            let fill = batch[0];
            batch[len..].fill(fill);
            flush_batch(&batch)?;
        }
        Ok(map)
    }

    fn entry_vector_version(&self) -> Result<(i64, i64, i64)> {
        let data_version: i64 = self
            .connection
            .query_row("PRAGMA data_version", [], |row| row.get(0))
            .map_err(sql_error)?;
        let schema_version: i64 = self
            .connection
            .query_row("PRAGMA schema_version", [], |row| row.get(0))
            .map_err(sql_error)?;
        let total_changes: i64 = self
            .connection
            .prepare_cached("SELECT total_changes()")
            .map_err(sql_error)?
            .query_row([], |row| row.get(0))
            .map_err(sql_error)?;
        Ok((data_version, schema_version, total_changes))
    }

    fn with_autocommit_entry_vectors<R>(
        &self,
        f: impl FnOnce(&CachedEntriesVectors) -> R,
    ) -> Result<R> {
        if let Some(db_path) = self
            .connection
            .path()
            .filter(|path| !path.is_empty() && *path != ":memory:")
        {
            if let Some(pooled) = pooled_read_db(Path::new(db_path)) {
                let loaded = {
                    let mut guard = pooled
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner);
                    guard.entry_vectors()
                };
                if let Ok(entries) = loaded {
                    return Ok(f(&entries));
                }
            }
        }
        let version = self.entry_vector_version()?;
        let cached = {
            let mut slot = self.vector_cache.borrow_mut();
            let existing = slot
                .as_ref()
                .filter(|cached| cached.version == version)
                .map(|cached| Arc::clone(&cached.entries));
            if let Some(entries) = existing {
                entries
            } else {
                let entries = Arc::new(load_entries_vectors(&self.connection).map_err(sql_error)?);
                *slot = Some(CachedEntryVectors {
                    version,
                    entries: Arc::clone(&entries),
                });
                entries
            }
        };
        Ok(f(&cached))
    }

    fn vectors(&self, query: &str) -> Result<Vec<(i64, Vec<f32>)>> {
        let mut statement = self.connection.prepare_cached(query).map_err(sql_error)?;
        let mut rows = statement.query([]).map_err(sql_error)?;
        let mut out = Vec::new();
        while let Some(row) = rows.next().map_err(sql_error)? {
            let id: i64 = row.get(0).map_err(sql_error)?;
            let blob = row
                .get_ref(1)
                .and_then(|value| value.as_blob().map_err(rusqlite::Error::from))
                .map_err(sql_error)?;
            if let Some(vector) = vector_from_blob(blob) {
                out.push((id, vector));
            }
        }
        Ok(out)
    }

    pub(crate) fn entry_vectors(&self) -> Result<Vec<(i64, Vec<f32>)>> {
        self.vectors("SELECT id, vector FROM entries")
    }

    pub(crate) fn saved_layout(&self) -> Result<Vec<SavedPosition>> {
        let mut statement = self
            .connection
            .prepare_cached("SELECT entry_id, x, y, vector_hash FROM layout")
            .map_err(sql_error)?;
        let rows = statement
            .query_map([], |row| {
                Ok(SavedPosition {
                    entry_id: row.get(0)?,
                    x: row.get::<_, f64>(1)? as f32,
                    y: row.get::<_, f64>(2)? as f32,
                    // SQLite integers are signed; the fingerprint's bits are kept.
                    vector_hash: row.get::<_, i64>(3)? as u64,
                })
            })
            .map_err(sql_error)?;
        rows.collect::<rusqlite::Result<Vec<_>>>()
            .map_err(sql_error)
    }

    /// Replace the saved layout in one write, while the project is still
    /// enabled. An entry deleted since the layout was computed is skipped: its
    /// row would violate the foreign key and fail the whole save.
    pub(crate) fn save_layout(&mut self, positions: &[SavedPosition]) -> Result<Option<()>> {
        self.write_if_enabled(|database| {
            database
                .connection
                .prepare_cached("DELETE FROM layout")
                .map_err(sql_error)?
                .execute([])
                .map_err(sql_error)?;
            let mut statement = database
                .connection
                .prepare_cached(
                    "INSERT INTO layout (entry_id, x, y, vector_hash) \
                     SELECT ?1, ?2, ?3, ?4 WHERE EXISTS (SELECT 1 FROM entries WHERE id = ?1)",
                )
                .map_err(sql_error)?;
            for position in positions {
                statement
                    .execute(params![
                        position.entry_id,
                        f64::from(position.x),
                        f64::from(position.y),
                        position.vector_hash as i64
                    ])
                    .map_err(sql_error)?;
            }
            Ok(())
        })
    }

    fn source_vectors(&self) -> Result<Vec<(i64, Vec<f32>)>> {
        self.vectors("SELECT id, vector FROM sources")
    }

    #[cfg(test)]
    pub(crate) fn conversation(
        &self,
        provider: CliProvider,
        session_id: &str,
    ) -> Result<Option<ConversationRow>> {
        self.connection
            .prepare_cached(
                "SELECT provider, session_id, transcript_path, mtime, size, cursor, state,
                        attempts, processed_at, paused_at, title, vector IS NOT NULL
                 FROM sessions WHERE provider = ?1 AND session_id = ?2",
            )
            .map_err(sql_error)?
            .query_row(
                params![provider_key(provider), session_id],
                conversation_row,
            )
            .optional()
            .map_err(sql_error)
    }

    pub(crate) fn all_conversations(
        &self,
    ) -> Result<HashMap<(CliProvider, String), ConversationRow>> {
        let mut statement = self
            .connection
            .prepare_cached(
                "SELECT provider, session_id, transcript_path, mtime, size, cursor, state,
                        attempts, processed_at, paused_at, title, vector IS NOT NULL
                 FROM sessions",
            )
            .map_err(sql_error)?;
        let mut rows = statement.query([]).map_err(sql_error)?;
        let mut map = HashMap::new();
        while let Some(row) = rows.next().map_err(sql_error)? {
            let parsed = conversation_row(row).map_err(sql_error)?;
            map.insert((parsed.provider, parsed.session_id.clone()), parsed);
        }
        Ok(map)
    }

    pub(crate) fn save_conversation(&self, row: &ConversationRow) -> Result<()> {
        self.connection
            .prepare_cached(
                "INSERT INTO sessions (provider, session_id, transcript_path, mtime, size, cursor,
                                       state, attempts, processed_at, paused_at, title)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)
                 ON CONFLICT(provider, session_id) DO UPDATE SET
                    transcript_path = excluded.transcript_path, mtime = excluded.mtime,
                    size = excluded.size, cursor = excluded.cursor, state = excluded.state,
                    attempts = excluded.attempts, processed_at = excluded.processed_at,
                    paused_at = excluded.paused_at, title = excluded.title",
            )
            .map_err(sql_error)?
            .execute(params![
                provider_key(row.provider),
                row.session_id,
                row.transcript_path.to_string_lossy(),
                row.mtime as i64,
                row.size as i64,
                row.cursor as i64,
                row.state.key(),
                row.attempts,
                row.processed_at as i64,
                row.paused_at.map(|at| at as i64),
                row.title,
            ])
            .map(|_| ())
            .map_err(sql_error)
    }

    pub(crate) fn index_conversation(
        &self,
        provider: CliProvider,
        session_id: &str,
        text: &str,
        vector: &[f32],
    ) -> Result<()> {
        self.connection
            .prepare_cached(
                "UPDATE sessions SET text = ?3, vector = ?4 WHERE provider = ?1 AND session_id = ?2",
            )
            .map_err(sql_error)?
            .execute(params![
                provider_key(provider),
                session_id,
                text,
                vector_to_blob(vector)
            ])
            .map(|_| ())
            .map_err(sql_error)
    }

    fn session_hit_by_rowid(
        &self,
        project_id: Uuid,
        project_name: &str,
        rowid: i64,
        similarity: f32,
    ) -> Result<Option<IndexedSessionHit>> {
        session_hit_by_rowid_from_conn(
            &self.connection,
            project_id,
            project_name,
            rowid,
            similarity,
        )
    }

    /// 「処理できなかった会話 … [再試行]」: every `failed` mark, cleared at once.
    pub(crate) fn retry_failed(&self) -> Result<usize> {
        self.connection
            .prepare_cached(
                "UPDATE sessions SET state = 'pending', attempts = 0 WHERE state = 'failed'",
            )
            .map_err(sql_error)?
            .execute([])
            .map_err(sql_error)
    }

    pub(crate) fn set_pinned(&self, entry: i64, pinned: bool) -> Result<()> {
        self.connection
            .prepare_cached("UPDATE entries SET pinned = ?2 WHERE id = ?1")
            .map_err(sql_error)?
            .execute(params![entry, i64::from(pinned)])
            .map(|_| ())
            .map_err(sql_error)
    }

    pub(crate) fn delete_entry(&self, entry: i64) -> Result<()> {
        self.connection
            .prepare_cached("DELETE FROM entries WHERE id = ?1")
            .map_err(sql_error)?
            .execute(params![entry])
            .map(|_| ())
            .map_err(sql_error)
    }

    /// One reference: an entry opened in the tab, or printed to an agent.
    pub(crate) fn record_references(&self, entries: &[i64], now: u64) -> Result<()> {
        if entries.is_empty() {
            return Ok(());
        }
        let mut statement = self
            .connection
            .prepare_cached(
                "UPDATE entries SET reference_count = reference_count + 1, referenced_at = ?2
                 WHERE id = ?1",
            )
            .map_err(sql_error)?;
        if entries.len() == 1 {
            statement
                .execute(params![entries[0], now as i64])
                .map_err(sql_error)?;
            return Ok(());
        }
        self.connection
            .execute_batch("BEGIN IMMEDIATE")
            .map_err(sql_error)?;
        let result = (|| -> Result<()> {
            for entry in entries {
                statement
                    .execute(params![entry, now as i64])
                    .map_err(sql_error)?;
            }
            Ok(())
        })();
        match result {
            Ok(()) => self.connection.execute_batch("COMMIT").map_err(sql_error),
            Err(error) => {
                let _ = self.connection.execute_batch("ROLLBACK");
                Err(error)
            }
        }
    }

    /// Insert a judged entry, or — within `KNOWLEDGE_DEDUPE_COSINE` of one
    /// already there — reinforce that one instead. Returns whether it was new.
    pub(crate) fn add_or_reinforce(
        &self,
        entry: &NewEntry,
        source: &NewSource,
        now: u64,
        may_insert: bool,
    ) -> Result<AddOutcome> {
        let mut nearest: Option<(i64, f32)> = None;
        if self.connection.is_autocommit() && entry.vector.len() == EMBEDDING_DIMENSIONS {
            self.with_autocommit_entry_vectors(|index| {
                let count = index
                    .all_ids
                    .len()
                    .min(index.all_flat.len() / EMBEDDING_DIMENSIONS);
                let ids = &index.all_ids[..count];
                let flat = &index.all_flat[..count * EMBEDDING_DIMENSIONS];
                let (chunks4, rem) = flat.as_chunks::<{ EMBEDDING_DIMENSIONS * 4 }>();
                let mut idx = 0usize;
                for block in chunks4 {
                    let sims = dot4_batch(
                        &block[0..EMBEDDING_DIMENSIONS],
                        &block[EMBEDDING_DIMENSIONS..EMBEDDING_DIMENSIONS * 2],
                        &block[EMBEDDING_DIMENSIONS * 2..EMBEDDING_DIMENSIONS * 3],
                        &block[EMBEDDING_DIMENSIONS * 3..EMBEDDING_DIMENSIONS * 4],
                        &entry.vector,
                    );
                    for (k, &similarity) in sims.iter().enumerate() {
                        if nearest.is_none_or(|(_, best)| {
                            similarity.total_cmp(&best) == std::cmp::Ordering::Greater
                        }) {
                            nearest = Some((ids[idx + k], similarity));
                        }
                    }
                    idx += 4;
                }
                for vec in rem.as_chunks::<EMBEDDING_DIMENSIONS>().0 {
                    let similarity = dot_flat(vec, &entry.vector);
                    if nearest.is_none_or(|(_, best)| {
                        similarity.total_cmp(&best) == std::cmp::Ordering::Greater
                    }) {
                        nearest = Some((ids[idx], similarity));
                    }
                    idx += 1;
                }
            })?;
        } else if entry.vector.len() == EMBEDDING_DIMENSIONS {
            let mut statement = self
                .connection
                .prepare_cached("SELECT id, vector FROM entries ORDER BY id")
                .map_err(sql_error)?;
            let mut rows = statement.query([]).map_err(sql_error)?;
            while let Some(row) = rows.next().map_err(sql_error)? {
                let id: i64 = row.get(0).map_err(sql_error)?;
                let blob = row
                    .get_ref(1)
                    .and_then(|value| value.as_blob().map_err(rusqlite::Error::from))
                    .map_err(sql_error)?;
                let Some(similarity) = cosine_blob(&entry.vector, blob) else {
                    continue;
                };
                if nearest.is_none_or(|(_, best)| {
                    similarity.total_cmp(&best) == std::cmp::Ordering::Greater
                }) {
                    nearest = Some((id, similarity));
                }
            }
        }
        let entry_id = match nearest {
            Some((id, similarity)) if similarity >= KNOWLEDGE_DEDUPE_COSINE => {
                self.connection
                    .prepare_cached(
                        "UPDATE entries SET recurrences = recurrences + 1, reinforced_at = ?2,
                                            verified = MAX(verified, ?3)
                         WHERE id = ?1",
                    )
                    .map_err(sql_error)?
                    .execute(params![id, now as i64, entry.verified])
                    .map_err(sql_error)?;
                self.insert_source(id, source, now)?;
                return Ok(AddOutcome::Reinforced(id));
            }
            _ if !may_insert => return Ok(AddOutcome::Refused),
            _ => {
                self.connection
                    .prepare_cached(
                        "INSERT INTO entries (kind, title, body, created_at, reinforced_at, referenced_at,
                                              reference_count, recurrences, pinned, verified, vector)
                         VALUES (?1, ?2, ?3, ?4, ?4, ?4, 0, 0, 0, ?5, ?6)",
                    )
                    .map_err(sql_error)?
                    .execute(params![
                        entry.kind.key(),
                        entry.title,
                        entry.body,
                        now as i64,
                        entry.verified,
                        vector_to_blob(&entry.vector)
                    ])
                    .map_err(sql_error)?;
                self.connection.last_insert_rowid()
            }
        };
        self.insert_source(entry_id, source, now)?;
        Ok(AddOutcome::Added(entry_id))
    }

    /// The unpinned entries nearest the query vectors, best first.
    pub(crate) fn related_entries(&self, queries: &[Vec<f32>]) -> Result<Vec<KnownEntry>> {
        let valid_queries: Vec<&[f32]> = queries
            .iter()
            .filter(|q| q.len() == EMBEDDING_DIMENSIONS)
            .map(Vec::as_slice)
            .collect();
        if valid_queries.is_empty() {
            return Ok(Vec::new());
        }
        let mut heap = std::collections::BinaryHeap::with_capacity(KNOWLEDGE_JUDGE_KNOWN_ENTRIES);
        if self.connection.is_autocommit() {
            self.with_autocommit_entry_vectors(|index| {
                const TILE_CANDIDATES: usize = 64;
                let count = index
                    .unpinned_ids
                    .len()
                    .min(index.unpinned_flat.len() / EMBEDDING_DIMENSIONS);
                let ids = &index.unpinned_ids[..count];
                let flat = &index.unpinned_flat[..count * EMBEDDING_DIMENSIONS];
                let mut order = 0usize;
                let mut tile_start = 0usize;
                while tile_start < count {
                    let tile_end = (tile_start + TILE_CANDIDATES).min(count);
                    let tile_len = tile_end - tile_start;
                    let tile_flat =
                        &flat[tile_start * EMBEDDING_DIMENSIONS..tile_end * EMBEDDING_DIMENSIONS];
                    let mut best = [f32::NEG_INFINITY; TILE_CANDIDATES];
                    let mut saw_any = [false; TILE_CANDIDATES];
                    let (chunks4, rem) = tile_flat.as_chunks::<{ EMBEDDING_DIMENSIONS * 4 }>();
                    let rem_start = chunks4.len() * 4;
                    let rem_cands = rem.as_chunks::<EMBEDDING_DIMENSIONS>().0;
                    for &query in &valid_queries {
                        for (b_idx, block) in chunks4.iter().enumerate() {
                            let sims = dot4_batch(
                                &block[0..EMBEDDING_DIMENSIONS],
                                &block[EMBEDDING_DIMENSIONS..EMBEDDING_DIMENSIONS * 2],
                                &block[EMBEDDING_DIMENSIONS * 2..EMBEDDING_DIMENSIONS * 3],
                                &block[EMBEDDING_DIMENSIONS * 3..EMBEDDING_DIMENSIONS * 4],
                                query,
                            );
                            let base = b_idx * 4;
                            for k in 0..4 {
                                let sim = sims[k];
                                best[base + k] = if saw_any[base + k] {
                                    best[base + k].max(sim)
                                } else {
                                    saw_any[base + k] = true;
                                    sim
                                };
                            }
                        }
                        for (r_idx, cand) in rem_cands.iter().enumerate() {
                            let sim = dot_flat(cand, query);
                            let slot = rem_start + r_idx;
                            best[slot] = if saw_any[slot] {
                                best[slot].max(sim)
                            } else {
                                saw_any[slot] = true;
                                sim
                            };
                        }
                    }
                    for local in 0..tile_len {
                        let similarity = best[local];
                        if saw_any[local] && similarity >= KNOWLEDGE_SEARCH_MIN_COSINE {
                            push_top_k(
                                &mut heap,
                                KNOWLEDGE_JUDGE_KNOWN_ENTRIES,
                                similarity,
                                order,
                                ids[tile_start + local],
                            );
                            order += 1;
                        }
                    }
                    tile_start = tile_end;
                }
            })?;
        } else {
            let mut statement = self
                .connection
                .prepare_cached("SELECT id, vector FROM entries WHERE pinned = 0 ORDER BY id")
                .map_err(sql_error)?;
            let mut rows = statement.query([]).map_err(sql_error)?;
            let mut order = 0usize;
            while let Some(row) = rows.next().map_err(sql_error)? {
                let id: i64 = row.get(0).map_err(sql_error)?;
                let blob = row
                    .get_ref(1)
                    .and_then(|value| value.as_blob().map_err(rusqlite::Error::from))
                    .map_err(sql_error)?;
                let mut best: Option<f32> = None;
                for &query in &valid_queries {
                    if let Some(similarity) = cosine_blob(query, blob) {
                        best = Some(best.map_or(similarity, |prev| prev.max(similarity)));
                    }
                }
                let Some(similarity) = best else {
                    continue;
                };
                if similarity >= KNOWLEDGE_SEARCH_MIN_COSINE {
                    push_top_k(
                        &mut heap,
                        KNOWLEDGE_JUDGE_KNOWN_ENTRIES,
                        similarity,
                        order,
                        id,
                    );
                    order += 1;
                }
            }
        }
        let scored = finish_top_k(heap);
        let mut known_statement = self
            .connection
            .prepare_cached("SELECT title, body FROM entries WHERE id = ?1")
            .map_err(sql_error)?;
        scored
            .into_iter()
            .map(|entry| {
                known_statement
                    .query_row(params![entry.item], |row| {
                        Ok(KnownEntry {
                            id: entry.item,
                            title: row.get(0)?,
                            body: row.get(1)?,
                        })
                    })
                    .map_err(sql_error)
            })
            .collect()
    }

    /// Put a new item's content in place of an existing entry; `false` when
    /// the entry is pinned or gone.
    pub(crate) fn replace_entry(
        &self,
        id: i64,
        entry: &NewEntry,
        source: &NewSource,
        now: u64,
    ) -> Result<bool> {
        let changed = self
            .connection
            .prepare_cached(
                "UPDATE entries SET kind = ?2, title = ?3, body = ?4, verified = ?5, vector = ?6,
                                    recurrences = recurrences + 1, reinforced_at = ?7
                 WHERE id = ?1 AND pinned = 0",
            )
            .map_err(sql_error)?
            .execute(params![
                id,
                entry.kind.key(),
                entry.title,
                entry.body,
                entry.verified,
                vector_to_blob(&entry.vector),
                now as i64
            ])
            .map_err(sql_error)?;
        if changed == 0 {
            return Ok(false);
        }
        self.connection
            .prepare_cached("DELETE FROM promotions WHERE entry_id = ?1")
            .map_err(sql_error)?
            .execute(params![id])
            .map_err(sql_error)?;
        self.insert_source(id, source, now)?;
        Ok(true)
    }

    fn insert_source(&self, entry: i64, source: &NewSource, now: u64) -> Result<()> {
        self.connection
            .prepare_cached(
                "INSERT INTO sources (entry_id, provider, session_id, transcript_path, exchange_index,
                                      recorded_at, text, vector)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            )
            .map_err(sql_error)?
            .execute(params![
                entry,
                provider_key(source.provider),
                source.session_id,
                source.transcript_path.to_string_lossy(),
                source.exchange_index as i64,
                now as i64,
                source.text,
                vector_to_blob(&source.vector),
            ])
            .map(|_| ())
            .map_err(sql_error)
    }

    /// Remove unpinned entries below `KNOWLEDGE_REMOVE_FRESHNESS`, then the
    /// least fresh unpinned ones while more than `KNOWLEDGE_MAX_ENTRIES`
    /// remain. Returns how many went.
    pub(crate) fn prune(&self, now: u64) -> Result<usize> {
        // From one query without bodies, vectors, or source joins so prune stays
        // lightweight and another connection's delete cannot make `total - removed` wrap.
        let mut statement = self
            .connection
            .prepare_cached(
                "SELECT id, created_at, reinforced_at, referenced_at,
                        reference_count, recurrences, pinned
                 FROM entries",
            )
            .map_err(sql_error)?;
        let rows = statement
            .query_map([], |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, i64>(1)?.max(0) as u64,
                    row.get::<_, i64>(2)?.max(0) as u64,
                    row.get::<_, i64>(3)?.max(0) as u64,
                    row.get::<_, i64>(4)?.max(0) as u32,
                    row.get::<_, i64>(5)?.max(0) as u32,
                    row.get::<_, bool>(6)?,
                ))
            })
            .map_err(sql_error)?
            .collect::<rusqlite::Result<Vec<_>>>()
            .map_err(sql_error)?;
        let total = rows.len();
        let mut unpinned: Vec<(i64, f64)> = rows
            .into_iter()
            .filter(|(_, _, _, _, _, _, pinned)| !*pinned)
            .map(
                |(
                    id,
                    created_at,
                    reinforced_at,
                    referenced_at,
                    reference_count,
                    recurrences,
                    _,
                )| {
                    let last_used = created_at.max(reinforced_at).max(referenced_at);
                    (id, freshness(last_used, reference_count, recurrences, now))
                },
            )
            .collect();
        unpinned.sort_by(|left, right| left.1.total_cmp(&right.1));
        let mut removed = 0;
        for (id, fresh) in unpinned {
            if fresh >= KNOWLEDGE_REMOVE_FRESHNESS
                && total.saturating_sub(removed) <= KNOWLEDGE_MAX_ENTRIES
            {
                break;
            }
            self.delete_entry(id)?;
            removed += 1;
        }
        Ok(removed)
    }

    /// Delete everything this project collected. 「ナレッジを削除…」.
    pub(crate) fn clear(&self) -> Result<()> {
        self.connection
            .execute_batch(
                "DELETE FROM promotions; DELETE FROM sources; DELETE FROM entries; DELETE FROM sessions;",
            )
            .map_err(sql_error)
    }

    pub(crate) fn promotions(&self) -> Result<HashMap<i64, PromotionRecord>> {
        let mut statement = self
            .connection
            .prepare_cached("SELECT entry_id, state, target, updated_at FROM promotions")
            .map_err(sql_error)?;
        let rows = statement
            .query_map([], |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, Option<String>>(2)?,
                    row.get::<_, i64>(3)?,
                ))
            })
            .map_err(sql_error)?
            .collect::<rusqlite::Result<Vec<_>>>()
            .map_err(sql_error)?;
        let mut map = HashMap::new();
        for (entry_id, state, target, updated_at) in rows {
            let Some(state) = PromotionState::from_key(&state) else {
                continue;
            };
            let target = target.as_deref().and_then(PromotionTarget::from_key);
            map.insert(
                entry_id,
                PromotionRecord {
                    entry_id,
                    state,
                    target,
                    updated_at: updated_at.max(0) as u64,
                },
            );
        }
        Ok(map)
    }

    pub(crate) fn set_promotion(
        &self,
        entry_id: i64,
        state: PromotionState,
        target: Option<PromotionTarget>,
        now: u64,
    ) -> Result<()> {
        self.connection
            .prepare_cached(
                "INSERT INTO promotions (entry_id, state, target, updated_at)
                 VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT(entry_id) DO UPDATE
                 SET state = excluded.state,
                     target = excluded.target,
                     updated_at = excluded.updated_at",
            )
            .map_err(sql_error)?
            .execute(params![
                entry_id,
                state.key(),
                target.map(PromotionTarget::key),
                now as i64
            ])
            .map(|_| ())
            .map_err(sql_error)
    }

    /// Clear and switch off as one write, so a run's `write_if_enabled` sees
    /// either both or neither.
    pub(crate) fn clear_and_disable(&mut self) -> Result<()> {
        self.transaction(|database| {
            database.clear()?;
            database.set_enabled(false)
        })
    }

    /// A run's write: inside `BEGIN IMMEDIATE`, and only while the project is
    /// still enabled. A run keeps its connection for minutes (a judge call
    /// alone may take two), and 「収集を止める」 or 「ナレッジを削除…」 in that
    /// window must not be written back over. `None` when it was switched off.
    pub(crate) fn write_if_enabled<T>(
        &mut self,
        work: impl FnOnce(&Self) -> Result<T>,
    ) -> Result<Option<T>> {
        self.transaction(|database| {
            if database.enabled()? {
                work(database).map(Some)
            } else {
                Ok(None)
            }
        })
    }

    fn transaction<T>(&mut self, work: impl FnOnce(&Self) -> Result<T>) -> Result<T> {
        self.connection
            .execute_batch("BEGIN IMMEDIATE")
            .map_err(sql_error)?;
        match work(self) {
            Ok(value) => {
                self.connection.execute_batch("COMMIT").map_err(sql_error)?;
                Ok(value)
            }
            Err(error) => {
                let _ = self.connection.execute_batch("ROLLBACK");
                Err(error)
            }
        }
    }
}

fn conversation_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<ConversationRow> {
    let provider: String = row.get(0)?;
    Ok(ConversationRow {
        provider: provider_from_key(&provider).unwrap_or_default(),
        session_id: row.get(1)?,
        transcript_path: PathBuf::from(row.get::<_, String>(2)?),
        mtime: row.get::<_, i64>(3)?.max(0) as u64,
        size: row.get::<_, i64>(4)?.max(0) as u64,
        cursor: row.get::<_, i64>(5)?.max(0) as usize,
        state: ConversationState::from_key(&row.get::<_, String>(6)?),
        attempts: row.get::<_, i64>(7)?.max(0) as u32,
        processed_at: row.get::<_, i64>(8)?.max(0) as u64,
        paused_at: row.get::<_, Option<i64>>(9)?.map(|at| at.max(0) as u64),
        title: row.get(10)?,
        indexed: row.get(11)?,
    })
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct NewEntry {
    pub(crate) kind: KnowledgeKind,
    pub(crate) title: String,
    pub(crate) body: String,
    pub(crate) verified: bool,
    pub(crate) vector: Vec<f32>,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct NewSource {
    pub(crate) provider: CliProvider,
    pub(crate) session_id: String,
    pub(crate) transcript_path: PathBuf,
    pub(crate) exchange_index: usize,
    pub(crate) text: String,
    pub(crate) vector: Vec<f32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AddOutcome {
    Added(i64),
    Reinforced(i64),
    /// An existing entry now says what this item says (change 257).
    Replaced(i64),
    /// Pinned entries fill the base; nothing new is added.
    Refused,
}

// ---------------------------------------------------------------------------
// Exchanges.

/// One person turn and the agent turns answering it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Exchange {
    pub(crate) index: usize,
    pub(crate) person: String,
    pub(crate) agent: String,
}

impl Exchange {
    /// What is embedded: both halves, cut to `KNOWLEDGE_EXCHANGE_MAX_CHARS`.
    pub(crate) fn text(&self) -> String {
        exchange_text(&self.person, &self.agent)
    }
}

fn take_chars_prefix(text: &str, max_chars: usize) -> (&str, usize) {
    if max_chars == 0 {
        return ("", 0);
    }
    if text.is_ascii() {
        let len = text.len().min(max_chars);
        return (&text[..len], len);
    }
    let mut count = 0;
    for (idx, _) in text.char_indices() {
        if count == max_chars {
            return (&text[..idx], count);
        }
        count += 1;
    }
    (text, count)
}

pub(crate) fn exchange_text(person: &str, agent: &str) -> String {
    let person = person.trim();
    let agent = agent.trim();
    let (person_slice, person_chars) = take_chars_prefix(person, KNOWLEDGE_EXCHANGE_MAX_CHARS);
    if person_chars == KNOWLEDGE_EXCHANGE_MAX_CHARS {
        return person_slice.to_owned();
    }
    let remaining = KNOWLEDGE_EXCHANGE_MAX_CHARS - person_chars;
    if remaining <= 2 {
        let mut out = String::with_capacity(person_slice.len() + remaining);
        out.push_str(person_slice);
        out.push_str(&"\n\n"[..remaining]);
        return out;
    }
    let (agent_slice, _) = take_chars_prefix(agent, remaining - 2);
    let mut out = String::with_capacity(person_slice.len() + 2 + agent_slice.len());
    out.push_str(person_slice);
    out.push_str("\n\n");
    out.push_str(agent_slice);
    out
}

/// Turns as `read_transcript_conversation` returns them, into exchanges. Agent
/// turns before the first person turn have nothing to answer and are dropped.
pub(crate) fn split_exchanges(turns: &[(&'static str, String)]) -> Vec<Exchange> {
    let mut exchanges: Vec<Exchange> = Vec::new();
    for (role, text) in turns {
        if *role == "user" {
            exchanges.push(Exchange {
                index: exchanges.len(),
                person: text.clone(),
                agent: String::new(),
            });
        } else if let Some(last) = exchanges.last_mut() {
            if !last.agent.is_empty() {
                last.agent.push_str("\n\n");
            }
            last.agent.push_str(text);
        }
    }
    exchanges
}

// ---------------------------------------------------------------------------
// The first step: rank, locally.

/// Labelled examples of what to keep — a decision with its reason, a cause and
/// its fix, a procedure, a pitfall, a project fact. Measured 2026-10-16:
/// abstract one-line anchors ("a design decision and its reason") separated
/// keep from drop by ±0.05 and did not separate them; whole example exchanges
/// do. Each one is in the golden fixture, so changing one means regenerating
/// its vector (`embedding_golden_fixture_is_well_formed`).
pub(crate) const KEEP_EXEMPLARS: [&str; 10] = [
    "なぜ restore で最初のターンが消えるの？\n\nheader 行を session_meta として捨てていたのが原因です。TRANSCRIPT_VOCABULARY に分類を追加して、最初のターンが残るように直しました。",
    "リトライ回数はどうする？\n\n3回で打ち切ります。tmux が起動直後に落ちるケースでは無限に再起動してしまうためです。MAX_RESPAWN_ATTEMPTS = 3 にしました。",
    "リリースの手順を教えて\n\nbash scripts/package-macos.sh で dist/Operon.app を作り、起動中のアプリを終了してから scripts/replace-macos-bundle.sh で /Applications を置き換えます。",
    "Why does the build fail on CI but not locally?\n\nCI uses rustc 1.88.0 from rust-toolchain.toml, and `is_none_or` was stabilised later. I replaced it with `map_or(true, ..)` so it compiles on the pinned toolchain.",
    "agy で --print を使うときの注意点は？\n\n--sandbox を付けないとファイルに書き込みます。判定や下書きのような読み取り専用の用途では必ず --print --sandbox を付けてください。",
    "Where does Operon keep its data?\n\nEverything is under ~/Library/Application Support/com.local.operon/: store-v2.json is the index, written atomically under a flock, and shared-sessions/ holds transcript snapshots with mode 0600.",
    "テストが時々落ちるのはなぜ？\n\n並列実行で同じ一時ディレクトリを使っていたのが原因でした。tempdir をテストごとに作るように変えたところ、100回連続で通りました。",
    "Should we store the opt-in flag in store-v2.json?\n\nNo. Changing the store needs a migration and a schema bump; the knowledge database can hold the flag in its own meta table, so the store stays untouched.",
    "コミットが gate に拒否された\n\ngate-commit.sh は worktree の外を -C で指すコミットを拒否します。コミットは worktree のディレクトリから実行してください。",
    "How do I run the ignored tests?\n\nThey need a live claude, codex, or agy. Run `cargo test --locked -- --ignored` with those CLIs signed in; CI runs them as a non-blocking job.",
];

/// Labelled examples of what to drop: thanks, "continue", raw listings, retry
/// chatter.
pub(crate) const DROP_EXEMPLARS: [&str; 10] = [
    "ありがとう！\n\nどういたしまして。ほかに何かあれば言ってください。",
    "続けて\n\nはい、続けます。",
    "src の中身を見せて\n\nsrc/app.rs src/cli.rs src/main.rs src/store.rs src/tests.rs があります。",
    "もう一回テストを回して\n\ncargo test を再実行しました。まだ1件失敗しています。もう一度確認します。",
    "ok\n\nUnderstood. Let me know when you want me to continue.",
    "git status\n\nOn branch main. Your branch is up to date with 'origin/main'. nothing to commit, working tree clean",
    "Can you read that file again?\n\nSure, here it is again: (file contents shown above).",
    "おはよう\n\nおはようございます！今日は何をしましょうか？",
    "Try again\n\nRetrying the command now... It is still running. I will check the output shortly.",
    "ls docs\n\nREADME.md  sdlc/  DESIGN.md  CHANGELOG.md",
];

/// The exemplars' vectors, embedded once per run.
#[derive(Clone)]
pub(crate) struct Exemplars {
    keep: Vec<Vec<f32>>,
    drop: Vec<Vec<f32>>,
    keep_flat: Vec<f32>,
    drop_flat: Vec<f32>,
}

fn flatten_fixed_vectors(vectors: &[Vec<f32>]) -> Vec<f32> {
    if vectors
        .iter()
        .all(|vector| vector.len() == EMBEDDING_DIMENSIONS)
    {
        let mut flat = Vec::with_capacity(vectors.len() * EMBEDDING_DIMENSIONS);
        for vector in vectors {
            flat.extend_from_slice(vector);
        }
        flat
    } else {
        Vec::new()
    }
}

impl Exemplars {
    pub(crate) fn embed(embedder: &dyn Embedder) -> Result<Self> {
        let inputs = KEEP_EXEMPLARS
            .iter()
            .chain(DROP_EXEMPLARS.iter())
            .map(|text| classification_input(text))
            .collect::<Vec<_>>();
        let mut vectors = embedder.embed(&inputs)?;
        let drop = vectors.split_off(KEEP_EXEMPLARS.len());
        let keep_flat = flatten_fixed_vectors(&vectors);
        let drop_flat = flatten_fixed_vectors(&drop);
        Ok(Self {
            keep: vectors,
            drop,
            keep_flat,
            drop_flat,
        })
    }

    pub(crate) fn count() -> usize {
        KEEP_EXEMPLARS.len() + DROP_EXEMPLARS.len()
    }
}

#[inline]
fn insert_top3(top: &mut [f32; 3], len: &mut usize, sim: f32) {
    if *len < 3 {
        top[*len] = sim;
        *len += 1;
        let mut i = *len - 1;
        while i > 0 && top[i].total_cmp(&top[i - 1]) == std::cmp::Ordering::Greater {
            top.swap(i, i - 1);
            i -= 1;
        }
    } else if sim.total_cmp(&top[2]) == std::cmp::Ordering::Greater {
        top[2] = sim;
        if top[2].total_cmp(&top[1]) == std::cmp::Ordering::Greater {
            top.swap(2, 1);
            if top[1].total_cmp(&top[0]) == std::cmp::Ordering::Greater {
                top.swap(1, 0);
            }
        }
    }
}

fn mean_top3(vector: &[f32], references: &[Vec<f32>], flat: &[f32]) -> f32 {
    let mut top = [0.0_f32; 3];
    let mut len = 0usize;
    if !flat.is_empty() && vector.len() == EMBEDDING_DIMENSIONS {
        let (chunks4, rem) = flat.as_chunks::<{ EMBEDDING_DIMENSIONS * 4 }>();
        for block in chunks4 {
            let sims = dot4_batch(
                &block[0..EMBEDDING_DIMENSIONS],
                &block[EMBEDDING_DIMENSIONS..EMBEDDING_DIMENSIONS * 2],
                &block[EMBEDDING_DIMENSIONS * 2..EMBEDDING_DIMENSIONS * 3],
                &block[EMBEDDING_DIMENSIONS * 3..EMBEDDING_DIMENSIONS * 4],
                vector,
            );
            for &sim in &sims {
                insert_top3(&mut top, &mut len, sim);
            }
        }
        for vec in rem.as_chunks::<EMBEDDING_DIMENSIONS>().0 {
            insert_top3(&mut top, &mut len, dot_flat(vec, vector));
        }
    } else {
        for reference in references {
            insert_top3(&mut top, &mut len, cosine(vector, reference));
        }
    }
    if len == 0 {
        return 0.0;
    }
    top[..len].iter().sum::<f32>() / len as f32
}

fn contains_ascii_case_insensitive(haystack: &str, needle: &[u8]) -> bool {
    haystack
        .as_bytes()
        .windows(needle.len())
        .any(|window| window.eq_ignore_ascii_case(needle))
}

/// 0.02 each for a code span, a file path, an error line, and a stated reason.
pub(crate) fn structure_bonus(text: &str) -> f32 {
    let code = text.contains('`');
    let path = text
        .split_whitespace()
        .any(|token| token.contains('/') && token.contains('.'));
    let error = contains_ascii_case_insensitive(text, b"error")
        || contains_ascii_case_insensitive(text, b"failed")
        || text.contains("エラー")
        || text.contains("失敗");
    let reason = contains_ascii_case_insensitive(text, b"because")
        || text.contains("ため")
        || text.contains("原因");
    0.02 * (usize::from(code) + usize::from(path) + usize::from(error) + usize::from(reason)) as f32
}

pub(crate) fn exchange_score(text: &str, vector: &[f32], exemplars: &Exemplars) -> f32 {
    mean_top3(vector, &exemplars.keep, &exemplars.keep_flat)
        - mean_top3(vector, &exemplars.drop, &exemplars.drop_flat)
        + structure_bonus(text)
}

/// An exchange that quotes the knowledge command is the base reading itself
/// back; it is never a candidate.
pub(crate) fn quotes_knowledge_command(text: &str) -> bool {
    static PATTERN: std::sync::LazyLock<String> =
        std::sync::LazyLock::new(|| format!("{KNOWLEDGE_CLI_SUBCOMMAND} search"));
    text.contains(PATTERN.as_str())
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Candidate {
    pub(crate) exchange: Exchange,
    pub(crate) text: String,
    pub(crate) vector: Vec<f32>,
    pub(crate) score: f32,
}

/// The first step. Short exchanges and ones quoting the knowledge command are
/// not embedded at all; copies of a recorded source are dropped; the rest are
/// ranked and the top `KNOWLEDGE_CANDIDATES_PER_CONVERSATION` at or above
/// `KNOWLEDGE_CANDIDATE_MIN_SCORE` go on to the judge.
#[cfg(test)]
pub(crate) fn rank_candidates(
    exchanges: &[Exchange],
    vectors: &[Vec<f32>],
    exemplars: &Exemplars,
    recorded_sources: &[(i64, Vec<f32>)],
) -> Vec<Candidate> {
    rank_candidates_with_texts(exchanges, None, vectors, exemplars, recorded_sources)
}

fn matches_recorded_source(
    vector: &[f32],
    recorded_sources: &[(i64, Vec<f32>)],
    sources_flat: &[f32],
) -> bool {
    if !sources_flat.is_empty() && vector.len() == EMBEDDING_DIMENSIONS {
        let (chunks4, rem) = sources_flat.as_chunks::<{ EMBEDDING_DIMENSIONS * 4 }>();
        for block in chunks4 {
            let sims = dot4_batch(
                &block[0..EMBEDDING_DIMENSIONS],
                &block[EMBEDDING_DIMENSIONS..EMBEDDING_DIMENSIONS * 2],
                &block[EMBEDDING_DIMENSIONS * 2..EMBEDDING_DIMENSIONS * 3],
                &block[EMBEDDING_DIMENSIONS * 3..EMBEDDING_DIMENSIONS * 4],
                vector,
            );
            if sims.iter().any(|&sim| sim >= KNOWLEDGE_COPY_COSINE) {
                return true;
            }
        }
        return rem
            .as_chunks::<EMBEDDING_DIMENSIONS>()
            .0
            .iter()
            .any(|src| dot_flat(src, vector) >= KNOWLEDGE_COPY_COSINE);
    }
    recorded_sources
        .iter()
        .any(|(_, source)| cosine(source, vector) >= KNOWLEDGE_COPY_COSINE)
}

fn rank_candidates_with_texts(
    exchanges: &[Exchange],
    texts: Option<&[String]>,
    vectors: &[Vec<f32>],
    exemplars: &Exemplars,
    recorded_sources: &[(i64, Vec<f32>)],
) -> Vec<Candidate> {
    let sources_flat = if recorded_sources.len() >= 4
        && vectors.len() >= 2
        && recorded_sources
            .iter()
            .all(|(_, s)| s.len() == EMBEDDING_DIMENSIONS)
    {
        let mut flat = Vec::with_capacity(recorded_sources.len() * EMBEDDING_DIMENSIONS);
        for (_, s) in recorded_sources {
            flat.extend_from_slice(s);
        }
        flat
    } else {
        Vec::new()
    };
    let mut candidates = exchanges
        .iter()
        .enumerate()
        .zip(vectors)
        .filter(|(_, vector)| !matches_recorded_source(vector, recorded_sources, &sources_flat))
        .map(|((index, exchange), vector)| {
            let text = texts
                .and_then(|texts| texts.get(index))
                .cloned()
                .unwrap_or_else(|| exchange.text());
            Candidate {
                score: exchange_score(&text, vector, exemplars),
                exchange: exchange.clone(),
                text,
                vector: vector.clone(),
            }
        })
        .filter(|candidate| candidate.score >= KNOWLEDGE_CANDIDATE_MIN_SCORE)
        .collect::<Vec<_>>();
    candidates.sort_by(|left, right| right.score.total_cmp(&left.score));
    candidates.truncate(KNOWLEDGE_CANDIDATES_PER_CONVERSATION);
    candidates
}

fn rankable_text(text: &str) -> bool {
    text.chars().count() >= KNOWLEDGE_EXCHANGE_MIN_CHARS && !quotes_knowledge_command(text)
}

/// Which exchanges are worth embedding for ranking at all.
#[cfg(test)]
pub(crate) fn rankable(exchange: &Exchange) -> bool {
    rankable_text(&exchange.text())
}

// ---------------------------------------------------------------------------
// The second step: the conversation's own CLI judges.

/// An existing entry offered to the judge, which may say a new item replaces
/// it (change 257).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct KnownEntry {
    pub(crate) id: i64,
    pub(crate) title: String,
    pub(crate) body: String,
}

pub(crate) fn judge_prompt(candidates: &[Candidate], known: &[KnownEntry]) -> String {
    let mut prompt = String::from(
        "You are curating a project knowledge base from one coding-agent conversation. \
Below are numbered candidate exchanges from it. Keep only knowledge a later conversation in \
this project would need: a decision and its reason, a cause and its fix, a procedure, a \
pitfall, or a fact about the project. Skip small talk, progress reports, raw listings, and \
anything that only mattered at that moment.\n\n\
Answer with only a JSON array, no prose and no code fence, of 0 to 5 objects:\n\
{\"kind\": \"decision\" | \"cause\" | \"procedure\" | \"pitfall\" | \"fact\", \
\"title\": \"at most 40 characters\", \"body\": \"at most 400 characters, understandable on its own\", \
\"verified\": true | false, \"candidate\": <the candidate's number>}\n\
Set verified to true only when the conversation itself shows the knowledge was checked: a test \
or a command ran and its output confirmed it, or the person confirmed it. Set it to false for a \
hypothesis, a plan, or a claim nobody checked. A later conversation relies on a verified entry \
without checking it again and checks an unverified one first, so when verified is true, say in \
the body how it was confirmed.\n\
Write title and body in the language the conversation uses. Never copy secrets, tokens, \
passwords, or personal data. Answer [] when nothing is worth keeping.\n",
    );
    if !known.is_empty() {
        prompt.push_str(
            "\nBelow are existing entries of this knowledge base, numbered E1, E2, and so on. When \
the conversation shows that one of them is wrong or out of date, add \"replaces\": <its E number, \
as an integer> to the item that says what is true now; that item then takes the entry's place. \
Leave replaces out when an item only repeats or adds to an entry.\n\nExisting entries:\n",
        );
        for (number, entry) in (1..).zip(known.iter().take(KNOWLEDGE_JUDGE_KNOWN_ENTRIES)) {
            prompt.push_str(&format!("[E{number}] {}\n{}\n", entry.title, entry.body));
        }
        prompt.push_str("\nCandidate exchanges:\n");
    }
    for (number, candidate) in (1..).zip(candidates) {
        let person: String = candidate
            .exchange
            .person
            .chars()
            .take(KNOWLEDGE_JUDGE_PERSON_CHARS)
            .collect();
        let agent: String = candidate
            .exchange
            .agent
            .chars()
            .take(KNOWLEDGE_JUDGE_AGENT_CHARS)
            .collect();
        let block = format!("\n[{number}]\nPerson: {person}\nAgent: {agent}\n");
        if prompt.len() + block.len() > KNOWLEDGE_JUDGE_PROMPT_MAX_BYTES {
            break;
        }
        prompt.push_str(&block);
    }
    prompt
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct JudgedEntry {
    pub(crate) kind: KnowledgeKind,
    pub(crate) title: String,
    pub(crate) body: String,
    pub(crate) verified: bool,
    /// Index into the candidates the prompt listed.
    pub(crate) candidate: usize,
    /// Index into the existing entries the prompt listed, when this item
    /// replaces one of them.
    pub(crate) replaces: Option<usize>,
}

/// The judge's answer, or `None` when it is not the array the prompt asked
/// for. Items naming an unknown kind or a candidate that was not offered are
/// dropped; titles and bodies past their limits are cut.
pub(crate) fn parse_judge_answer(
    answer: &str,
    offered: usize,
    known: usize,
) -> Option<Vec<JudgedEntry>> {
    let start = answer.find('[')?;
    let end = answer.rfind(']')?;
    if end < start {
        return None;
    }
    let items: Vec<serde_json::Value> = serde_json::from_str(&answer[start..=end]).ok()?;
    Some(
        items
            .iter()
            .filter_map(|item| {
                let kind = KnowledgeKind::from_key(item.get("kind")?.as_str()?.trim())?;
                let title = item.get("title")?.as_str()?.trim();
                let body = item.get("body")?.as_str()?.trim();
                let number = item.get("candidate")?.as_u64()? as usize;
                (!title.is_empty() && !body.is_empty() && (1..=offered).contains(&number)).then(
                    || JudgedEntry {
                        kind,
                        title: title.chars().take(KNOWLEDGE_TITLE_MAX_CHARS).collect(),
                        body: body.chars().take(KNOWLEDGE_BODY_MAX_CHARS).collect(),
                        verified: item
                            .get("verified")
                            .and_then(serde_json::Value::as_bool)
                            .unwrap_or(false),
                        candidate: number - 1,
                        replaces: item
                            .get("replaces")
                            .and_then(serde_json::Value::as_u64)
                            .and_then(|number| usize::try_from(number).ok())
                            .filter(|number| (1..=known).contains(number))
                            .map(|number| number - 1),
                    },
                )
            })
            .take(KNOWLEDGE_JUDGE_MAX_ENTRIES)
            .collect(),
    )
}

/// What came back from a judge CLI.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum JudgeOutcome {
    Answer(String),
    /// Missing, not signed in, timed out, or exited non-zero: not the
    /// conversation's fault, so nothing is spent and the next run tries again.
    Pause(String),
}

pub(crate) trait Judge {
    fn judge(&self, provider: CliProvider, prompt: &str) -> JudgeOutcome;
}

/// The production judge: the conversation's own CLI first when available and
/// healthy, falling back to any other installed CLI in
/// `knowledge_judge_providers` order, read-only and ephemeral, run in
/// `knowledge_judge_directory` so it never becomes a conversation of the
/// project it is judging.
pub(crate) struct CliJudge {
    pub(crate) directory: PathBuf,
    failed: std::sync::Mutex<Vec<CliProvider>>,
}

impl CliJudge {
    pub(crate) fn new(directory: PathBuf) -> Self {
        Self {
            directory,
            failed: std::sync::Mutex::new(Vec::new()),
        }
    }

    /// The child a judge call runs: the provider's read-only, ephemeral
    /// invocation, inside the judge directory rather than any project's tree.
    pub(crate) fn command(&self, provider: CliProvider, prompt: &str) -> Command {
        let (program, arguments) = knowledge_judge_command(provider, prompt);
        let mut command = Command::new(program);
        command.args(arguments).current_dir(&self.directory);
        command
    }

    /// Try `preferred` first, then the remaining supported CLIs in
    /// `knowledge_judge_providers` order, skipping any CLI that is not
    /// installed or that has already returned `Pause` earlier in this run.
    pub(crate) fn judge_with(
        &self,
        preferred: CliProvider,
        prompt: &str,
        available: impl Fn(CliProvider) -> bool,
        mut run_one: impl FnMut(CliProvider, &str) -> JudgeOutcome,
    ) -> JudgeOutcome {
        let mut first_pause = None;
        for candidate in knowledge_judge_providers(preferred) {
            if self
                .failed
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .contains(&candidate)
            {
                continue;
            }
            if !available(candidate) {
                continue;
            }
            match run_one(candidate, prompt) {
                JudgeOutcome::Answer(answer) => return JudgeOutcome::Answer(answer),
                JudgeOutcome::Pause(reason) => {
                    let mut failed = self
                        .failed
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner);
                    if !failed.contains(&candidate) {
                        failed.push(candidate);
                    }
                    drop(failed);
                    first_pause.get_or_insert(reason);
                }
            }
        }
        JudgeOutcome::Pause(first_pause.unwrap_or_default())
    }
}

impl Judge for CliJudge {
    fn judge(&self, provider: CliProvider, prompt: &str) -> JudgeOutcome {
        if let Err(error) = create_private_knowledge_directory(&self.directory) {
            return JudgeOutcome::Pause(error.to_string());
        }
        self.judge_with(
            provider,
            prompt,
            |candidate| {
                let (program, _) = knowledge_judge_command(candidate, "");
                tool_available(&program)
            },
            |candidate, prompt| {
                let mut command = self.command(candidate, prompt);
                match run_command_with_output_limit(
                    &mut command,
                    Duration::from_secs(KNOWLEDGE_JUDGE_SECONDS),
                    KNOWLEDGE_JUDGE_ANSWER_MAX_BYTES,
                    COMMAND_ERROR_MAX_BYTES,
                ) {
                    Ok(output) if output.output.status.success() => JudgeOutcome::Answer(
                        String::from_utf8_lossy(&output.output.stdout).into_owned(),
                    ),
                    Ok(output) => JudgeOutcome::Pause(
                        String::from_utf8_lossy(&output.output.stderr)
                            .trim()
                            .chars()
                            .take(200)
                            .collect(),
                    ),
                    Err(error) => JudgeOutcome::Pause(error.to_string()),
                }
            },
        )
    }
}

// ---------------------------------------------------------------------------
// A run.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct RunLimits {
    pub(crate) processed: usize,
    pub(crate) embeddings: usize,
    pub(crate) wall: Duration,
    pub(crate) idle_seconds: u64,
}

impl Default for RunLimits {
    fn default() -> Self {
        Self {
            processed: KNOWLEDGE_SESSIONS_PER_RUN,
            embeddings: KNOWLEDGE_EMBEDDINGS_PER_RUN,
            wall: Duration::from_secs(KNOWLEDGE_RUN_SECONDS),
            idle_seconds: KNOWLEDGE_IDLE_SECONDS,
        }
    }
}

/// What a run did to one project, for the tab's status line.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct RunReport {
    pub(crate) processed: usize,
    pub(crate) added: usize,
    pub(crate) reinforced: usize,
    pub(crate) replaced: usize,
    pub(crate) removed: usize,
    pub(crate) judge_calls: usize,
    /// The CLI that could not judge; the run stopped judging there.
    pub(crate) paused: Option<CliProvider>,
    pub(crate) capped: bool,
    pub(crate) full_of_pinned: bool,
    pub(crate) rebuilding: Option<(usize, usize)>,
    /// Conversations left for a later run by a budget.
    pub(crate) deferred: usize,
    pub(crate) embeddings: usize,
}

struct Budget {
    embeddings_left: usize,
    deadline: Instant,
}

impl Budget {
    fn spend(&mut self, count: usize) -> bool {
        if count > self.embeddings_left || Instant::now() >= self.deadline {
            return false;
        }
        self.embeddings_left -= count;
        true
    }

    fn exhausted(&self) -> bool {
        self.embeddings_left == 0 || Instant::now() >= self.deadline
    }
}

fn file_stamp(path: &Path) -> Option<(u64, u64)> {
    let metadata = fs::metadata(path).ok()?;
    let mtime = metadata
        .modified()
        .ok()?
        .duration_since(UNIX_EPOCH)
        .ok()?
        .as_secs();
    Some((mtime, metadata.len()))
}

/// Conversations with no pause first, in the order given (newest first); then
/// the paused ones, oldest pause first. A conversation whose prompt makes its
/// CLI fail every time then only ever blocks itself.
pub(crate) fn order_for_run(sessions: Vec<(CliSession, Option<u64>)>) -> Vec<CliSession> {
    let (mut paused, fresh): (Vec<_>, Vec<_>) = sessions
        .into_iter()
        .partition(|(_, paused_at)| paused_at.is_some());
    paused.sort_by_key(|(_, paused_at)| *paused_at);
    fresh
        .into_iter()
        .chain(paused)
        .map(|(session, _)| session)
        .collect()
}

pub(crate) fn utc_day(now: u64) -> u64 {
    now / 86_400
}

/// One project's run: rebuild vectors from another model, prune, then read,
/// rank, judge, and store the conversations given (newest first, at most
/// `KNOWLEDGE_SESSIONS_LISTED_PER_RUN`), within `limits`.
pub(crate) fn run_project(
    database: &mut KnowledgeDatabase,
    sessions: &[CliSession],
    embedder: &dyn Embedder,
    judge: &dyn Judge,
    now: u64,
    limits: RunLimits,
    progress: &dyn Fn(usize, usize),
) -> Result<RunReport> {
    let mut report = RunReport::default();
    if !database.enabled()? {
        return Ok(report);
    }
    let mut budget = Budget {
        embeddings_left: limits.embeddings,
        deadline: Instant::now() + limits.wall,
    };
    if !database.model_matches()? {
        let progress = rebuild_vectors(database, embedder, &mut budget)?;
        report.embeddings = limits.embeddings - budget.embeddings_left;
        if let Some(progress) = progress {
            report.rebuilding = Some(progress);
            return Ok(report);
        }
    }
    report.removed += database
        .write_if_enabled(|database| database.prune(now))?
        .unwrap_or(0);
    // Embedded on the first conversation that needs ranking, so a run with
    // nothing new to read never loads the model. Source vectors are loaded
    // alongside that first ranking conversation and kept up to date in memory.
    let mut exemplars: Option<Exemplars> = None;
    let mut source_vectors: Option<Vec<(i64, Vec<f32>)>> = None;

    let mut known_conversations = database.all_conversations()?;
    let mut queue = Vec::new();
    for session in sessions.iter().take(KNOWLEDGE_SESSIONS_LISTED_PER_RUN) {
        // Grok Build stores assistant replies remotely rather than locally, so
        // skip it instead of marking sessions as unexpectedly unreadable.
        if session.provider == CliProvider::Grok {
            continue;
        }
        let paused_at = known_conversations
            .get(&(session.provider, session.id.clone()))
            .and_then(|row| row.paused_at);
        queue.push((session.clone(), paused_at));
    }
    let mut paused_providers = Vec::new();
    let ordered = order_for_run(queue);
    let total = ordered.len().min(limits.processed);
    for session in ordered {
        progress(report.processed, total);
        if report.processed >= limits.processed || budget.exhausted() {
            report.deferred += 1;
            continue;
        }
        let outcome = process_conversation(
            database,
            &session,
            &mut known_conversations,
            embedder,
            judge,
            &mut exemplars,
            &mut source_vectors,
            &mut budget,
            now,
            limits,
            &mut paused_providers,
            &mut report,
        )?;
        match outcome {
            Processed::Read => report.processed += 1,
            Processed::Skipped => {}
            Processed::OutOfBudget => report.deferred += 1,
            Processed::Disabled => return Ok(report),
        }
    }
    report.removed += database
        .write_if_enabled(|database| database.prune(now))?
        .unwrap_or(0);
    report.embeddings = limits.embeddings - budget.embeddings_left;
    Ok(report)
}

enum Processed {
    Read,
    Skipped,
    OutOfBudget,
    /// The project was switched off or cleared while this run was going.
    Disabled,
}

#[allow(clippy::too_many_arguments)]
fn process_conversation(
    database: &mut KnowledgeDatabase,
    session: &CliSession,
    known_conversations: &mut HashMap<(CliProvider, String), ConversationRow>,
    embedder: &dyn Embedder,
    judge: &dyn Judge,
    exemplars: &mut Option<Exemplars>,
    source_vectors: &mut Option<Vec<(i64, Vec<f32>)>>,
    budget: &mut Budget,
    now: u64,
    limits: RunLimits,
    paused_providers: &mut Vec<CliProvider>,
    report: &mut RunReport,
) -> Result<Processed> {
    if session.provider == CliProvider::Grok {
        return Ok(Processed::Skipped);
    }
    let opencode_id = if session.native_id.is_empty() {
        session.id.as_str()
    } else {
        session.native_id.as_str()
    };
    let existing = known_conversations
        .get(&(session.provider, session.id.clone()))
        .cloned();
    let transcript = full_history_restore_transcript(session).ok();
    let stamp = transcript
        .as_deref()
        .and_then(|path| match session.provider {
            CliProvider::OpenCode => read_opencode_session_stamp_in(path, opencode_id),
            _ => file_stamp(path),
        });
    let mut row = existing.clone().unwrap_or(ConversationRow {
        provider: session.provider,
        session_id: session.id.clone(),
        transcript_path: transcript.clone().unwrap_or_else(|| session.path.clone()),
        mtime: 0,
        size: 0,
        cursor: 0,
        state: ConversationState::Pending,
        attempts: 0,
        processed_at: 0,
        paused_at: None,
        title: None,
        indexed: false,
    });
    let (Some(transcript), Some((mtime, size))) = (transcript, stamp) else {
        // A busy OpenCode SQLite database can momentarily fail the stamp check;
        // leave it untouched so the next run retries instead of recording Unreadable.
        if session.provider == CliProvider::OpenCode && session.path.is_file() {
            return Ok(Processed::Skipped);
        }
        if row.state != ConversationState::Unreadable {
            row.state = ConversationState::Unreadable;
            row.processed_at = now;
            if database
                .write_if_enabled(|database| database.save_conversation(&row))?
                .is_none()
            {
                return Ok(Processed::Disabled);
            }
        }
        return Ok(Processed::Skipped);
    };
    // Still being written: leave it for a run after the conversation settles.
    if now.saturating_sub(mtime) < limits.idle_seconds {
        return Ok(Processed::Skipped);
    }
    let unchanged = existing.is_some() && row.mtime == mtime && row.size == size;
    match row.state {
        ConversationState::TooLarge | ConversationState::Unreadable if unchanged => {
            return Ok(Processed::Skipped);
        }
        ConversationState::Failed
            if unchanged
                && now.saturating_sub(row.processed_at) < KNOWLEDGE_FAILED_RETRY_DAYS * 86_400 =>
        {
            return Ok(Processed::Skipped);
        }
        ConversationState::Pending
            if unchanged && row.indexed && row.paused_at.is_none() && row.attempts == 0 =>
        {
            return Ok(Processed::Skipped);
        }
        ConversationState::Failed => {
            row.attempts = 0;
        }
        _ => {}
    }
    row.state = ConversationState::Pending;
    row.transcript_path = transcript.clone();
    row.title = session.title.clone().or(row.title);
    let turns = match session.provider {
        CliProvider::OpenCode => {
            match read_opencode_conversation_classified_in(&transcript, opencode_id) {
                Ok((turns, _)) => turns,
                Err(OpenCodeReadError::Transient(_)) => return Ok(Processed::Skipped),
                Err(error) => {
                    row.state = match error {
                        OpenCodeReadError::TooLarge(_) => ConversationState::TooLarge,
                        OpenCodeReadError::NotFound(_) => ConversationState::Unreadable,
                        OpenCodeReadError::Transient(_) => return Ok(Processed::Skipped),
                    };
                    row.mtime = mtime;
                    row.size = size;
                    row.processed_at = now;
                    if database
                        .write_if_enabled(|database| database.save_conversation(&row))?
                        .is_none()
                    {
                        return Ok(Processed::Disabled);
                    }
                    return Ok(Processed::Skipped);
                }
            }
        }
        _ => match read_transcript_conversation(&transcript, session.provider) {
            Ok((turns, _)) => turns,
            Err(_) => {
                row.state = if fs::File::open(&transcript).is_ok() {
                    ConversationState::TooLarge
                } else {
                    ConversationState::Unreadable
                };
                row.mtime = mtime;
                row.size = size;
                row.processed_at = now;
                if database
                    .write_if_enabled(|database| database.save_conversation(&row))?
                    .is_none()
                {
                    return Ok(Processed::Disabled);
                }
                return Ok(Processed::Skipped);
            }
        },
    };
    let exchanges = split_exchanges(&turns);
    // The conversation's own vector, for 「ローカル履歴」: its title and opening.
    let index_text = exchanges
        .first()
        .map(|first| document_input(row.title.as_deref(), &first.text()));
    let needs_index = !row.indexed && index_text.is_some();
    let new: Vec<Exchange> = exchanges
        .iter()
        .skip(row.cursor)
        .take(KNOWLEDGE_EXCHANGES_PER_CONVERSATION)
        .cloned()
        .collect();
    let mut rankable_exchanges = Vec::new();
    let mut rankable_texts = Vec::new();
    for exchange in &new {
        let text = exchange.text();
        if rankable_text(&text) {
            rankable_exchanges.push(exchange.clone());
            rankable_texts.push(text);
        }
    }
    if exemplars.is_none() && !rankable_exchanges.is_empty() {
        if let Some(cached) = embedder.cached_exemplars() {
            *exemplars = Some(cached);
        }
    }
    let exemplar_cost = if exemplars.is_none() && !rankable_exchanges.is_empty() {
        Exemplars::count()
    } else {
        0
    };
    if !budget.spend(rankable_exchanges.len() + usize::from(needs_index) + exemplar_cost) {
        return Ok(Processed::OutOfBudget);
    }
    if exemplar_cost > 0 {
        let embedded = Exemplars::embed(embedder)?;
        embedder.store_exemplars(&embedded);
        *exemplars = Some(embedded);
    }
    let index = match (needs_index, index_text) {
        (true, Some(text)) => embedder
            .embed(std::slice::from_ref(&text))?
            .pop()
            .map(|vector| (text, vector)),
        _ => None,
    };
    let saved = database.write_if_enabled(|database| {
        database.save_conversation(&row)?;
        if let Some((text, vector)) = &index {
            database.index_conversation(session.provider, &session.id, text, vector)?;
        }
        Ok(())
    })?;
    if saved.is_none() {
        return Ok(Processed::Disabled);
    }
    row.indexed |= index.is_some();
    let candidates = if rankable_exchanges.is_empty() {
        Vec::new()
    } else {
        let inputs = rankable_texts
            .iter()
            .map(|text| classification_input(text))
            .collect::<Vec<_>>();
        let vectors = embedder.embed(&inputs)?;
        match exemplars.as_ref() {
            Some(exemplars) => {
                let recorded_sources = match source_vectors {
                    Some(cached) => cached,
                    None => source_vectors.insert(database.source_vectors()?),
                };
                rank_candidates_with_texts(
                    &rankable_exchanges,
                    Some(&rankable_texts),
                    &vectors,
                    exemplars,
                    recorded_sources,
                )
            }
            None => Vec::new(),
        }
    };
    let advanced_cursor = row.cursor + new.len();
    // The file's stamp is recorded only once every exchange in it has been
    // read: a conversation longer than one run's share stays "changed", so the
    // next run continues from the cursor instead of skipping the rest.
    let read_to_end = advanced_cursor >= exchanges.len();
    if candidates.is_empty() {
        row.cursor = advanced_cursor;
        if read_to_end {
            row.mtime = mtime;
            row.size = size;
        }
        row.processed_at = now;
        row.paused_at = None;
        if database
            .write_if_enabled(|database| database.save_conversation(&row))?
            .is_none()
        {
            return Ok(Processed::Disabled);
        }
        return Ok(Processed::Read);
    }
    if report.capped || paused_providers.contains(&session.provider) {
        return Ok(Processed::Skipped);
    }
    if database.judge_calls_on(utc_day(now))? >= KNOWLEDGE_DAILY_JUDGE_CALLS {
        report.capped = true;
        return Ok(Processed::Skipped);
    }
    // Existing entries near what the conversation talks about, so the judge can
    // say one is now wrong (change 257). Spent through the run's budget, never
    // past it; with nothing to offer, nothing extra is embedded.
    let known = if database.entry_count()? > 0 && budget.spend(candidates.len()) {
        let queries = candidates
            .iter()
            .map(|candidate| query_input(&candidate.text))
            .collect::<Vec<_>>();
        database.related_entries(&embedder.embed(&queries)?)?
    } else {
        Vec::new()
    };
    let prompt = judge_prompt(&candidates, &known);
    let answer = match judge.judge(session.provider, &prompt) {
        JudgeOutcome::Pause(_) => {
            report.paused.get_or_insert(session.provider);
            paused_providers.push(session.provider);
            row.paused_at = Some(now);
            if database
                .write_if_enabled(|database| database.save_conversation(&row))?
                .is_none()
            {
                return Ok(Processed::Disabled);
            }
            return Ok(Processed::Skipped);
        }
        JudgeOutcome::Answer(answer) => answer,
    };
    database.record_judge_call(utc_day(now))?;
    report.judge_calls += 1;
    let Some(judged) = parse_judge_answer(&answer, candidates.len(), known.len()) else {
        row.attempts += 1;
        row.paused_at = None;
        row.processed_at = now;
        if row.attempts >= KNOWLEDGE_FAILED_ATTEMPTS {
            row.state = ConversationState::Failed;
            row.mtime = mtime;
            row.size = size;
        }
        if database
            .write_if_enabled(|database| database.save_conversation(&row))?
            .is_none()
        {
            return Ok(Processed::Disabled);
        }
        return Ok(Processed::Read);
    };
    let entry_inputs = judged
        .iter()
        .map(|entry| document_input(Some(&entry.title), &entry.body))
        .collect::<Vec<_>>();
    // A judged answer is stored whole even past the embedding budget: the call
    // is spent, and dropping its result would spend it again next run.
    budget.embeddings_left = budget.embeddings_left.saturating_sub(entry_inputs.len());
    let entry_vectors = embedder.embed(&entry_inputs)?;
    let may_insert = may_add_entries(database.pinned_count()?);
    let mut added_sources: Vec<(i64, Vec<f32>)> = Vec::new();
    let stored = database.write_if_enabled(|database| {
        let mut replaced = Vec::new();
        for (entry, vector) in judged.iter().zip(entry_vectors) {
            let candidate = &candidates[entry.candidate];
            let new_entry = NewEntry {
                kind: entry.kind,
                title: entry.title.clone(),
                body: entry.body.clone(),
                verified: entry.verified,
                vector,
            };
            let source = NewSource {
                provider: session.provider,
                session_id: session.id.clone(),
                transcript_path: transcript.clone(),
                exchange_index: candidate.exchange.index,
                text: candidate.text.clone(),
                vector: candidate.vector.clone(),
            };
            // Each offered entry is replaced at most once per answer; a pinned
            // or vanished one, or a second claim on it, is stored as usual.
            let target = entry
                .replaces
                .filter(|index| !replaced.contains(index))
                .and_then(|index| known.get(index).map(|known| (index, known.id)));
            let outcome = match target {
                Some((index, id)) if database.replace_entry(id, &new_entry, &source, now)? => {
                    replaced.push(index);
                    AddOutcome::Replaced(id)
                }
                _ => database.add_or_reinforce(&new_entry, &source, now, may_insert)?,
            };
            match outcome {
                AddOutcome::Added(_) => {
                    report.added += 1;
                    added_sources.push((database.connection.last_insert_rowid(), source.vector));
                }
                AddOutcome::Reinforced(_) => {
                    report.reinforced += 1;
                    added_sources.push((database.connection.last_insert_rowid(), source.vector));
                }
                AddOutcome::Replaced(_) => {
                    report.replaced += 1;
                    added_sources.push((database.connection.last_insert_rowid(), source.vector));
                }
                AddOutcome::Refused => report.full_of_pinned = true,
            }
        }
        row.cursor = advanced_cursor;
        row.attempts = 0;
        row.paused_at = None;
        if read_to_end {
            row.mtime = mtime;
            row.size = size;
        }
        row.processed_at = now;
        database.save_conversation(&row)
    })?;
    if stored.is_some() {
        known_conversations.insert((row.provider, row.session_id.clone()), row);
        if let Some(cached) = source_vectors.as_mut() {
            cached.extend(added_sources);
        }
        Ok(Processed::Read)
    } else {
        Ok(Processed::Disabled)
    }
}

/// Req 21. A database whose vectors came from another model is re-embedded
/// from the text it stored, table by table, within the run's budget. Until the
/// last row is done `meta.model` keeps naming the old model, so search and the
/// pipeline compare nothing against a half-rebuilt base. `None` when finished.
fn rebuild_vectors(
    database: &mut KnowledgeDatabase,
    embedder: &dyn Embedder,
    budget: &mut Budget,
) -> Result<Option<(usize, usize)>> {
    const TABLES: [(&str, &str); 3] = [
        ("entries", "SELECT id, title, body FROM entries WHERE id > ?1 ORDER BY id"),
        ("sources", "SELECT id, '', text FROM sources WHERE id > ?1 ORDER BY id"),
        ("sessions", "SELECT rowid, '', text FROM sessions WHERE rowid > ?1 AND text IS NOT NULL ORDER BY rowid"),
    ];
    let total = database.count("SELECT COUNT(*) FROM entries")?
        + database.count("SELECT COUNT(*) FROM sources")?
        + database.count("SELECT COUNT(*) FROM sessions WHERE text IS NOT NULL")?;
    let mut table = database
        .meta("rebuild_table")?
        .unwrap_or_else(|| "entries".to_owned());
    let mut after: i64 = database
        .meta("rebuild_after_rowid")?
        .and_then(|value| value.parse().ok())
        .unwrap_or(0);
    let mut done = database
        .meta("rebuild_done")?
        .and_then(|value| value.parse().ok())
        .unwrap_or(0_usize);
    let start = TABLES
        .iter()
        .position(|(name, _)| *name == table)
        .unwrap_or(0);
    for (name, query) in TABLES.iter().skip(start) {
        if *name != table {
            table = (*name).to_owned();
            after = 0;
        }
        let rows = {
            let mut statement = database.connection.prepare(query).map_err(sql_error)?;
            let rows = statement
                .query_map(params![after], |row| {
                    Ok((
                        row.get::<_, i64>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, String>(2)?,
                    ))
                })
                .map_err(sql_error)?
                .collect::<rusqlite::Result<Vec<_>>>()
                .map_err(sql_error)?;
            rows
        };
        for chunk in rows.chunks(EMBEDDING_TEXTS_PER_CALL) {
            if !budget.spend(chunk.len()) {
                database.set_meta("rebuild_table", &table)?;
                database.set_meta("rebuild_after_rowid", &after.to_string())?;
                database.set_meta("rebuild_done", &done.to_string())?;
                return Ok(Some((done, total)));
            }
            let inputs = chunk
                .iter()
                .map(|(_, title, text)| match *name {
                    "entries" => document_input(Some(title), text),
                    "sources" => classification_input(text),
                    _ => text.clone(),
                })
                .collect::<Vec<_>>();
            let vectors = embedder.embed(&inputs)?;
            let update = match *name {
                "entries" => "UPDATE entries SET vector = ?2 WHERE id = ?1",
                "sources" => "UPDATE sources SET vector = ?2 WHERE id = ?1",
                _ => "UPDATE sessions SET vector = ?2 WHERE rowid = ?1",
            };
            database.transaction(|database| {
                let mut stmt = database
                    .connection
                    .prepare_cached(update)
                    .map_err(sql_error)?;
                for ((id, _, _), vector) in chunk.iter().zip(&vectors) {
                    stmt.execute(params![id, vector_to_blob(vector)])
                        .map_err(sql_error)?;
                }
                Ok(())
            })?;
            after = chunk.last().map_or(after, |(id, _, _)| *id);
            done += chunk.len();
        }
    }
    database.set_meta("model", EMBEDDING_MODEL_ID)?;
    database.set_meta("dimensions", &EMBEDDING_DIMENSIONS.to_string())?;
    for key in ["rebuild_table", "rebuild_after_rowid", "rebuild_done"] {
        database.delete_meta(key)?;
    }
    Ok(None)
}

// ---------------------------------------------------------------------------
// Search.

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct KnowledgeHit {
    pub(crate) entry: KnowledgeEntry,
    pub(crate) similarity: f32,
}

struct ScoredCandidate<T> {
    similarity: f32,
    order: usize,
    item: T,
}

impl<T> PartialEq for ScoredCandidate<T> {
    fn eq(&self, other: &Self) -> bool {
        self.similarity.total_cmp(&other.similarity) == std::cmp::Ordering::Equal
            && self.order == other.order
    }
}

impl<T> Eq for ScoredCandidate<T> {}

impl<T> PartialOrd for ScoredCandidate<T> {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl<T> Ord for ScoredCandidate<T> {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        other
            .similarity
            .total_cmp(&self.similarity)
            .then_with(|| self.order.cmp(&other.order))
    }
}

fn push_top_k<T>(
    heap: &mut std::collections::BinaryHeap<ScoredCandidate<T>>,
    limit: usize,
    similarity: f32,
    order: usize,
    item: T,
) {
    if limit == 0 {
        return;
    }
    if heap.len() < limit {
        heap.push(ScoredCandidate {
            similarity,
            order,
            item,
        });
    } else if let Some(worst) = heap.peek() {
        if similarity.total_cmp(&worst.similarity) == std::cmp::Ordering::Greater {
            heap.pop();
            heap.push(ScoredCandidate {
                similarity,
                order,
                item,
            });
        }
    }
}

fn finish_top_k<T>(
    heap: std::collections::BinaryHeap<ScoredCandidate<T>>,
) -> Vec<ScoredCandidate<T>> {
    let mut results = heap.into_vec();
    results.sort_by(|left, right| {
        right
            .similarity
            .total_cmp(&left.similarity)
            .then_with(|| left.order.cmp(&right.order))
    });
    results
}

/// Entries ranked by cosine to the query, at or above
/// `KNOWLEDGE_SEARCH_MIN_COSINE`. Nothing while vectors from another model are
/// still being rebuilt.
pub(crate) fn search_entries(
    database: &KnowledgeDatabase,
    embedder: &dyn Embedder,
    query: &str,
    limit: usize,
) -> Result<Vec<KnowledgeHit>> {
    if !database.model_matches()? || query.trim().is_empty() || limit == 0 {
        return Ok(Vec::new());
    }
    let Some(query_vector) = embedder.embed(&[query_input(query.trim())])?.pop() else {
        return Ok(Vec::new());
    };
    if query_vector.len() != EMBEDDING_DIMENSIONS {
        return Ok(Vec::new());
    }
    let mut heap = std::collections::BinaryHeap::with_capacity(limit.min(KNOWLEDGE_MAX_ENTRIES));
    if database.connection.is_autocommit() {
        database.with_autocommit_entry_vectors(|index| {
            let count = index
                .all_ids
                .len()
                .min(index.all_flat.len() / EMBEDDING_DIMENSIONS);
            let ids = &index.all_ids[..count];
            let flat = &index.all_flat[..count * EMBEDDING_DIMENSIONS];
            let (chunks4, rem) = flat.as_chunks::<{ EMBEDDING_DIMENSIONS * 4 }>();
            let mut idx = 0usize;
            let mut order = 0usize;
            for block in chunks4 {
                let sims = dot4_batch(
                    &block[0..EMBEDDING_DIMENSIONS],
                    &block[EMBEDDING_DIMENSIONS..EMBEDDING_DIMENSIONS * 2],
                    &block[EMBEDDING_DIMENSIONS * 2..EMBEDDING_DIMENSIONS * 3],
                    &block[EMBEDDING_DIMENSIONS * 3..EMBEDDING_DIMENSIONS * 4],
                    &query_vector,
                );
                for (k, &similarity) in sims.iter().enumerate() {
                    if similarity >= KNOWLEDGE_SEARCH_MIN_COSINE {
                        push_top_k(&mut heap, limit, similarity, order, ids[idx + k]);
                        order += 1;
                    }
                }
                idx += 4;
            }
            for vec in rem.as_chunks::<EMBEDDING_DIMENSIONS>().0 {
                let similarity = dot_flat(vec, &query_vector);
                if similarity >= KNOWLEDGE_SEARCH_MIN_COSINE {
                    push_top_k(&mut heap, limit, similarity, order, ids[idx]);
                    order += 1;
                }
                idx += 1;
            }
        })?;
    } else {
        let mut statement = database
            .connection
            .prepare_cached("SELECT id, vector FROM entries ORDER BY id")
            .map_err(sql_error)?;
        let mut rows = statement.query([]).map_err(sql_error)?;
        let mut order = 0usize;
        while let Some(row) = rows.next().map_err(sql_error)? {
            let id: i64 = row.get(0).map_err(sql_error)?;
            let blob = row
                .get_ref(1)
                .and_then(|value| value.as_blob().map_err(rusqlite::Error::from))
                .map_err(sql_error)?;
            let Some(similarity) = cosine_blob(&query_vector, blob) else {
                continue;
            };
            if similarity >= KNOWLEDGE_SEARCH_MIN_COSINE {
                push_top_k(&mut heap, limit, similarity, order, id);
                order += 1;
            }
        }
    }
    let top = finish_top_k(heap);
    let top_ids: Vec<i64> = top.iter().map(|c| c.item).collect();
    let mut fetched = database.entries_by_ids(&top_ids)?;
    let mut hits = Vec::with_capacity(top.len());
    for candidate in top {
        if let Some(entry) = fetched.remove(&candidate.item) {
            hits.push(KnowledgeHit {
                entry,
                similarity: candidate.similarity,
            });
        }
    }
    Ok(hits)
}

fn session_hit_by_rowid_from_conn(
    connection: &rusqlite::Connection,
    project_id: Uuid,
    project_name: &str,
    rowid: i64,
    similarity: f32,
) -> Result<Option<IndexedSessionHit>> {
    let mut statement = connection
        .prepare_cached(
            "SELECT provider, session_id, transcript_path, mtime, title
             FROM sessions WHERE rowid = ?1",
        )
        .map_err(sql_error)?;
    let row = statement
        .query_row(params![rowid], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, i64>(3)?,
                row.get::<_, Option<String>>(4)?,
            ))
        })
        .optional()
        .map_err(sql_error)?;
    Ok(row.map(
        |(provider, session_id, path, mtime, title)| IndexedSessionHit {
            project_id,
            project_name: project_name.to_owned(),
            provider: provider_from_key(&provider).unwrap_or_default(),
            session_id,
            title,
            transcript_path: PathBuf::from(path),
            updated_at: mtime.max(0) as u64,
            similarity,
        },
    ))
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct IndexedSessionHit {
    pub(crate) project_id: Uuid,
    pub(crate) project_name: String,
    pub(crate) provider: CliProvider,
    pub(crate) session_id: String,
    pub(crate) title: Option<String>,
    pub(crate) transcript_path: PathBuf,
    pub(crate) updated_at: u64,
    pub(crate) similarity: f32,
}

/// 「ローカル履歴」's 「意味で一致」: the indexed conversations of every enabled
/// project, ranked by cosine to the query.
pub(crate) fn search_indexed_sessions(
    root: &Path,
    projects: &[(Uuid, String)],
    embedder: &dyn Embedder,
    query: &str,
    limit: usize,
) -> Result<Vec<IndexedSessionHit>> {
    if query.trim().is_empty() || limit == 0 {
        return Ok(Vec::new());
    }
    enum ProjectSessionSource {
        Pooled(
            Arc<std::sync::Mutex<PooledReadDb>>,
            Arc<CachedSessionsVectors>,
        ),
        Fallback(KnowledgeDatabase),
    }
    let mut sources: Vec<(Uuid, String, ProjectSessionSource)> = Vec::new();
    for (project_id, name) in projects {
        let db_path = knowledge_database_path(root, *project_id);
        if !db_path.is_file() {
            continue;
        }
        let pooled_result = pooled_read_db(&db_path).map(|pooled| {
            let loaded = {
                let mut guard = pooled
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                guard.session_vectors()
            };
            (pooled, loaded)
        });
        match pooled_result {
            Some((pooled, Ok((schema_ok, enabled, model_ok, sessions)))) => {
                if !schema_ok {
                    return Err(anyhow!(tr(
                        "このナレッジは新しい Operon で作られています。Operon を更新してください。"
                    )));
                }
                if enabled && model_ok {
                    sources.push((
                        *project_id,
                        name.clone(),
                        ProjectSessionSource::Pooled(pooled, sessions),
                    ));
                }
            }
            _ => {
                let Some(database) = KnowledgeDatabase::open_existing(&db_path)? else {
                    continue;
                };
                if database.enabled()? && database.model_matches()? {
                    sources.push((
                        *project_id,
                        name.clone(),
                        ProjectSessionSource::Fallback(database),
                    ));
                }
            }
        }
    }
    if sources.is_empty() {
        return Ok(Vec::new());
    }
    let Some(query_vector) = embedder.embed(&[query_input(query.trim())])?.pop() else {
        return Ok(Vec::new());
    };
    if query_vector.len() != EMBEDDING_DIMENSIONS {
        return Ok(Vec::new());
    }
    let mut heap = std::collections::BinaryHeap::with_capacity(limit.min(256));
    let mut order = 0usize;
    for (db_index, (_, _, source)) in sources.iter().enumerate() {
        match source {
            ProjectSessionSource::Pooled(_, sessions) => {
                let count = sessions
                    .rowids
                    .len()
                    .min(sessions.flat.len() / EMBEDDING_DIMENSIONS);
                let rowids = &sessions.rowids[..count];
                let flat = &sessions.flat[..count * EMBEDDING_DIMENSIONS];
                let (chunks4, rem) = flat.as_chunks::<{ EMBEDDING_DIMENSIONS * 4 }>();
                let mut idx = 0usize;
                for block in chunks4 {
                    let sims = dot4_batch(
                        &block[0..EMBEDDING_DIMENSIONS],
                        &block[EMBEDDING_DIMENSIONS..EMBEDDING_DIMENSIONS * 2],
                        &block[EMBEDDING_DIMENSIONS * 2..EMBEDDING_DIMENSIONS * 3],
                        &block[EMBEDDING_DIMENSIONS * 3..EMBEDDING_DIMENSIONS * 4],
                        &query_vector,
                    );
                    for (k, &similarity) in sims.iter().enumerate() {
                        if similarity >= KNOWLEDGE_SESSION_MIN_COSINE {
                            push_top_k(
                                &mut heap,
                                limit,
                                similarity,
                                order,
                                (db_index, rowids[idx + k]),
                            );
                            order += 1;
                        }
                    }
                    idx += 4;
                }
                for vec in rem.as_chunks::<EMBEDDING_DIMENSIONS>().0 {
                    let similarity = dot_flat(vec, &query_vector);
                    if similarity >= KNOWLEDGE_SESSION_MIN_COSINE {
                        push_top_k(&mut heap, limit, similarity, order, (db_index, rowids[idx]));
                        order += 1;
                    }
                    idx += 1;
                }
            }
            ProjectSessionSource::Fallback(database) => {
                let mut statement = database
                    .connection
                    .prepare_cached("SELECT rowid, vector FROM sessions WHERE vector IS NOT NULL")
                    .map_err(sql_error)?;
                let mut rows = statement.query([]).map_err(sql_error)?;
                while let Some(row) = rows.next().map_err(sql_error)? {
                    let rowid: i64 = row.get(0).map_err(sql_error)?;
                    let blob = row
                        .get_ref(1)
                        .and_then(|value| value.as_blob().map_err(rusqlite::Error::from))
                        .map_err(sql_error)?;
                    let Some(similarity) = cosine_blob(&query_vector, blob) else {
                        continue;
                    };
                    if similarity >= KNOWLEDGE_SESSION_MIN_COSINE {
                        push_top_k(&mut heap, limit, similarity, order, (db_index, rowid));
                        order += 1;
                    }
                }
            }
        }
    }
    let top = finish_top_k(heap);
    let mut hits = Vec::with_capacity(top.len());
    for candidate in top {
        let (db_index, rowid) = candidate.item;
        let (project_id, name, source) = &sources[db_index];
        let hit = match source {
            ProjectSessionSource::Pooled(pooled, _) => {
                let guard = pooled
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                session_hit_by_rowid_from_conn(
                    &guard.connection,
                    *project_id,
                    name,
                    rowid,
                    candidate.similarity,
                )?
            }
            ProjectSessionSource::Fallback(database) => {
                database.session_hit_by_rowid(*project_id, name, rowid, candidate.similarity)?
            }
        };
        if let Some(hit) = hit {
            hits.push(hit);
        }
    }
    Ok(hits)
}

// ---------------------------------------------------------------------------
// Promoting recurring knowledge into AGENTS.md or .operon/prompts/.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PromotionTarget {
    AgentsMd,
    PromptTemplate,
}

impl PromotionTarget {
    pub(crate) fn key(self) -> &'static str {
        match self {
            Self::AgentsMd => "agents_md",
            Self::PromptTemplate => "prompt_template",
        }
    }

    pub(crate) fn from_key(key: &str) -> Option<Self> {
        match key {
            "agents_md" => Some(Self::AgentsMd),
            "prompt_template" => Some(Self::PromptTemplate),
            _ => None,
        }
    }

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::AgentsMd => tr("AGENTS.md（ルール）"),
            Self::PromptTemplate => tr(".operon/prompts/（テンプレート）"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PromotionState {
    Promoted,
    Dismissed,
}

impl PromotionState {
    pub(crate) fn key(self) -> &'static str {
        match self {
            Self::Promoted => "promoted",
            Self::Dismissed => "dismissed",
        }
    }

    pub(crate) fn from_key(key: &str) -> Option<Self> {
        match key {
            "promoted" => Some(Self::Promoted),
            "dismissed" => Some(Self::Dismissed),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct PromotionRecord {
    #[allow(dead_code)]
    pub(crate) entry_id: i64,
    pub(crate) state: PromotionState,
    pub(crate) target: Option<PromotionTarget>,
    pub(crate) updated_at: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PromotionReason {
    CrossCli(usize),
    Pinned,
    VerifiedRepeated,
    Repeated(u32),
}

impl PromotionReason {
    fn priority(self) -> u8 {
        match self {
            Self::CrossCli(_) => 4,
            Self::Pinned => 3,
            Self::VerifiedRepeated => 2,
            Self::Repeated(_) => 1,
        }
    }

    pub(crate) fn label(self) -> String {
        match self {
            Self::CrossCli(count) => tf!("{count} つの CLI で繰り返し出現", count = count),
            Self::Pinned => tr("固定済み · 重要な学び").to_owned(),
            Self::VerifiedRepeated => tr("検証済み · 繰り返し参照").to_owned(),
            Self::Repeated(count) => {
                tf!("複数セッションで繰り返し出現（{count} 回）", count = count)
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct PromotionProposal {
    pub(crate) entry_id: i64,
    pub(crate) reason: PromotionReason,
    pub(crate) recommended_target: PromotionTarget,
}

pub(crate) fn recommended_promotion_target(kind: KnowledgeKind) -> PromotionTarget {
    match kind {
        KnowledgeKind::Procedure => PromotionTarget::PromptTemplate,
        KnowledgeKind::Decision
        | KnowledgeKind::Pitfall
        | KnowledgeKind::Cause
        | KnowledgeKind::Fact => PromotionTarget::AgentsMd,
    }
}

/// Detect high-signal recurring, verified, or cross-CLI knowledge entries that
/// are good candidates to promote into `AGENTS.md` or `.operon/prompts/`.
pub(crate) fn promotion_proposals(
    entries: &[KnowledgeEntry],
    promotions: &HashMap<i64, PromotionRecord>,
) -> Vec<PromotionProposal> {
    let mut ranked: Vec<(u8, u32, i64, PromotionProposal)> = entries
        .iter()
        .filter_map(|entry| {
            if !matches!(
                entry.kind,
                KnowledgeKind::Pitfall | KnowledgeKind::Procedure | KnowledgeKind::Decision
            ) || promotions.contains_key(&entry.id)
            {
                return None;
            }
            let distinct_clis: HashSet<CliProvider> =
                entry.sources.iter().map(|source| source.provider).collect();
            let reason = if distinct_clis.len() >= 2 {
                PromotionReason::CrossCli(distinct_clis.len())
            } else if entry.pinned {
                PromotionReason::Pinned
            } else if entry.verified && (entry.recurrences >= 1 || entry.reference_count >= 2) {
                PromotionReason::VerifiedRepeated
            } else if entry.recurrences >= 2 {
                PromotionReason::Repeated(entry.recurrences)
            } else {
                return None;
            };
            let weight = entry.recurrences.saturating_add(entry.reference_count);
            Some((
                reason.priority(),
                weight,
                entry.id,
                PromotionProposal {
                    entry_id: entry.id,
                    reason,
                    recommended_target: recommended_promotion_target(entry.kind),
                },
            ))
        })
        .collect();
    ranked.sort_by(|a, b| b.0.cmp(&a.0).then(b.1.cmp(&a.1)).then(b.2.cmp(&a.2)));
    ranked
        .into_iter()
        .take(KNOWLEDGE_MAX_PROMOTION_PROPOSALS)
        .map(|(_, _, _, proposal)| proposal)
        .collect()
}

fn single_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub(crate) fn default_promotion_draft_from(
    title: &str,
    body: &str,
    target: PromotionTarget,
) -> String {
    let title = single_line(title);
    match target {
        PromotionTarget::AgentsMd => format!("- **{title}**: {}", single_line(body)),
        PromotionTarget::PromptTemplate => format!("# {title}\n\n{}\n", body.trim()),
    }
}

pub(crate) fn default_promotion_draft(entry: &KnowledgeEntry, target: PromotionTarget) -> String {
    default_promotion_draft_from(&entry.title, &entry.body, target)
}

pub(crate) fn promotion_prompt_slug(entry: &KnowledgeEntry) -> String {
    let mut slug = String::new();
    let mut last_dash = false;
    for ch in entry.title.chars() {
        let lower = ch.to_ascii_lowercase();
        if lower.is_ascii_alphanumeric() {
            slug.push(lower);
            last_dash = false;
        } else if !slug.is_empty() && !last_dash {
            slug.push('-');
            last_dash = true;
        }
        if slug.len() >= 48 {
            break;
        }
    }
    let trimmed = slug.trim_matches('-');
    if trimmed.is_empty() {
        format!("note-{}", entry.id)
    } else {
        trimmed.to_owned()
    }
}

pub(crate) fn is_safe_prompt_slug(slug: &str) -> bool {
    let mut chars = slug.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    slug.len() <= 64
        && (first.is_ascii_lowercase() || first.is_ascii_digit())
        && chars.all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || matches!(ch, '-' | '_'))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ClaudeMdLinkStatus {
    AlreadyLinked,
    MissingLink,
    NoClaudeMd,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct AgentsMdContext {
    pub(crate) agents_md_exists: bool,
    pub(crate) agents_md_lines: Option<usize>,
    pub(crate) claude_md_link: ClaudeMdLinkStatus,
}

impl AgentsMdContext {
    pub(crate) fn default_link_claude_md(self) -> bool {
        match self.claude_md_link {
            ClaudeMdLinkStatus::AlreadyLinked => false,
            ClaudeMdLinkStatus::MissingLink => true,
            ClaudeMdLinkStatus::NoClaudeMd => !self.agents_md_exists,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PromotionApplyResult {
    pub(crate) written_path: PathBuf,
    pub(crate) linked_claude_md: bool,
}

fn same_canonical_file(a: &Path, b: &Path) -> bool {
    match (fs::canonicalize(a), fs::canonicalize(b)) {
        (Ok(left), Ok(right)) => left == right,
        _ => false,
    }
}

fn resolve_repo_write_target(repo_dir: &Path, relative_name: &str) -> Result<PathBuf> {
    let path = repo_dir.join(relative_name);
    if let Ok(meta) = fs::symlink_metadata(&path) {
        if meta.file_type().is_symlink() {
            let canonical_root = fs::canonicalize(repo_dir)?;
            let canonical_target = fs::canonicalize(&path).map_err(|_| {
                anyhow!(tf!(
                    "{name} のシンボリックリンク先を読み取れません。",
                    name = relative_name
                ))
            })?;
            if !canonical_target.starts_with(&canonical_root) {
                return Err(anyhow!(tr(
                    "リポジトリ外を指すシンボリックリンクには書き込めません。"
                )));
            }
            return Ok(canonical_target);
        }
    }
    Ok(path)
}

fn check_repo_dir_not_escaping(repo_dir: &Path, dir: &Path) -> Result<()> {
    if let Ok(meta) = fs::symlink_metadata(dir) {
        if meta.file_type().is_symlink() {
            let canonical_root = fs::canonicalize(repo_dir)?;
            let canonical_dir = fs::canonicalize(dir).map_err(|_| {
                anyhow!(tr(
                    "リポジトリ外を指すシンボリックリンクには書き込めません。"
                ))
            })?;
            if !canonical_dir.starts_with(&canonical_root) {
                return Err(anyhow!(tr(
                    "リポジトリ外を指すシンボリックリンクには書き込めません。"
                )));
            }
        }
    }
    Ok(())
}

fn update_markdown_fence(line: &str, active: &mut Option<(char, usize)>) -> bool {
    let trimmed = line.trim_start();
    let Some(first) = trimmed.chars().next().filter(|ch| matches!(ch, '`' | '~')) else {
        return false;
    };
    let count = trimmed.chars().take_while(|ch| *ch == first).count();
    if count < 3 {
        return false;
    }
    match *active {
        None => {
            *active = Some((first, count));
            true
        }
        Some((marker, open_count))
            if marker == first
                && count >= open_count
                && trimmed[first.len_utf8() * count..].trim().is_empty() =>
        {
            *active = None;
            true
        }
        Some(_) => false,
    }
}

fn insert_under_agents_md_heading(existing: &str, heading: &str, draft: &str) -> String {
    if existing.trim().is_empty() {
        return format!("{heading}\n\n{draft}\n");
    }
    let lines: Vec<&str> = existing.lines().collect();
    let mut fence = None;
    let mut heading_index = None;
    for (index, line) in lines.iter().enumerate() {
        if update_markdown_fence(line, &mut fence) || fence.is_some() {
            continue;
        }
        if line.trim() == heading {
            heading_index = Some(index);
            break;
        }
    }
    let Some(h) = heading_index else {
        let base = existing.trim_end_matches('\n');
        return format!("{base}\n\n{heading}\n\n{draft}\n");
    };
    let mut fence = None;
    let mut section_end = lines.len();
    for (index, line) in lines.iter().enumerate().skip(h + 1) {
        if update_markdown_fence(line, &mut fence) || fence.is_some() {
            continue;
        }
        let trimmed = line.trim_start();
        if trimmed.starts_with("# ") || trimmed.starts_with("## ") {
            section_end = index;
            break;
        }
    }
    let insert_after = (h..section_end)
        .rev()
        .find(|&idx| !lines[idx].trim().is_empty())
        .unwrap_or(h);
    let draft_lines: Vec<&str> = draft.lines().collect();
    let mut out: Vec<&str> = Vec::with_capacity(lines.len() + draft_lines.len() + 3);
    out.extend_from_slice(&lines[..=insert_after]);
    if insert_after == h {
        out.push("");
    }
    out.extend_from_slice(&draft_lines);
    if insert_after + 1 == section_end && section_end < lines.len() {
        out.push("");
    }
    out.extend_from_slice(&lines[insert_after + 1..]);
    format!("{}\n", out.join("\n").trim_end_matches('\n'))
}

fn contains_agents_md_include(text: &str) -> bool {
    text.lines()
        .any(|line| line.trim() == CLAUDE_MD_AGENTS_INCLUDE)
}

pub(crate) fn prompt_template_file_path(repo_dir: &Path, slug: &str) -> PathBuf {
    repo_dir
        .join(PROMPT_TEMPLATES_RELATIVE_DIR)
        .join(format!("{slug}.md"))
}

pub(crate) fn agents_md_line_count(repo_dir: &Path) -> Option<usize> {
    let path = repo_dir.join(AGENTS_MD_FILENAME);
    if !path.is_file() {
        return None;
    }
    fs::read_to_string(path)
        .ok()
        .map(|text| text.lines().count())
}

pub(crate) fn inspect_agents_md_context(repo_dir: &Path) -> AgentsMdContext {
    let agents_path = repo_dir.join(AGENTS_MD_FILENAME);
    let claude_path = repo_dir.join(CLAUDE_MD_FILENAME);
    let agents_md_exists = agents_path.is_file();
    let agents_md_lines = agents_md_line_count(repo_dir);
    let claude_md_link = if agents_md_exists
        && claude_path.is_file()
        && same_canonical_file(&agents_path, &claude_path)
    {
        ClaudeMdLinkStatus::AlreadyLinked
    } else if claude_path.is_file() {
        match fs::read_to_string(&claude_path) {
            Ok(text) if contains_agents_md_include(&text.replace("\r\n", "\n")) => {
                ClaudeMdLinkStatus::AlreadyLinked
            }
            Ok(_) | Err(_) => ClaudeMdLinkStatus::MissingLink,
        }
    } else {
        ClaudeMdLinkStatus::NoClaudeMd
    };
    AgentsMdContext {
        agents_md_exists,
        agents_md_lines,
        claude_md_link,
    }
}

fn write_claude_md_link(claude_path: &Path, agents_target_path: &Path) -> Result<bool> {
    if same_canonical_file(claude_path, agents_target_path) {
        return Ok(false);
    }
    let updated = if claude_path.is_file() {
        let existing = fs::read_to_string(claude_path)?.replace("\r\n", "\n");
        if contains_agents_md_include(&existing) {
            return Ok(false);
        }
        if existing.trim().is_empty() {
            format!("{CLAUDE_MD_AGENTS_INCLUDE}\n")
        } else {
            format!(
                "{}\n\n{CLAUDE_MD_AGENTS_INCLUDE}\n",
                existing.trim_end_matches('\n')
            )
        }
    } else {
        format!("{CLAUDE_MD_AGENTS_INCLUDE}\n")
    };
    write_file_atomically(claude_path, updated.as_bytes())?.accept_best_effort_dir_sync();
    Ok(true)
}

pub(crate) fn apply_promotion_to_project(
    repo_dir: &Path,
    target: PromotionTarget,
    draft: &str,
    slug: &str,
    link_claude_md: bool,
) -> Result<PromotionApplyResult> {
    let trimmed = draft.trim();
    if trimmed.is_empty() {
        return Err(anyhow!(tr("反映する内容を入力してください。")));
    }
    match target {
        PromotionTarget::AgentsMd => {
            let target_path = resolve_repo_write_target(repo_dir, AGENTS_MD_FILENAME)?;
            // Validate CLAUDE.md target before writing AGENTS.md so an escaping
            // symlink refuses the whole operation cleanly.
            let claude_target = if link_claude_md {
                Some(resolve_repo_write_target(repo_dir, CLAUDE_MD_FILENAME)?)
            } else {
                None
            };
            let existing = if target_path.is_file() {
                fs::read_to_string(&target_path)?.replace("\r\n", "\n")
            } else {
                String::new()
            };
            let normalized_draft = trimmed.replace("\r\n", "\n");
            let duplicate = existing
                .lines()
                .any(|line| line.trim() == normalized_draft.trim())
                || (!normalized_draft.contains('\n') && existing.trim() == normalized_draft.trim())
                || (normalized_draft.contains('\n') && existing.contains(&normalized_draft));
            if duplicate {
                return Err(anyhow!(tr("同じ内容がすでに AGENTS.md にあります。")));
            }
            let updated = insert_under_agents_md_heading(
                &existing,
                AGENTS_MD_LEARNED_HEADING,
                &normalized_draft,
            );
            write_file_atomically(&target_path, updated.as_bytes())?.accept_best_effort_dir_sync();
            let linked_claude_md = if let Some(claude_path) = claude_target {
                write_claude_md_link(&claude_path, &target_path)?
            } else {
                false
            };
            Ok(PromotionApplyResult {
                written_path: repo_dir.join(AGENTS_MD_FILENAME),
                linked_claude_md,
            })
        }
        PromotionTarget::PromptTemplate => {
            if !is_safe_prompt_slug(slug) {
                return Err(anyhow!(tr(
                    "テンプレート名には半角英小文字・数字・ハイフン・アンダースコアのみ使えます。"
                )));
            }
            let operon_dir = repo_dir.join(".operon");
            check_repo_dir_not_escaping(repo_dir, &operon_dir)?;
            let dir = repo_dir.join(PROMPT_TEMPLATES_RELATIVE_DIR);
            check_repo_dir_not_escaping(repo_dir, &dir)?;
            let path = prompt_template_file_path(repo_dir, slug);
            if path.exists() || fs::symlink_metadata(&path).is_ok() {
                return Err(anyhow!(tf!(
                    ".operon/prompts/{slug}.md はすでに存在します。別の名前にしてください。",
                    slug = slug
                )));
            }
            fs::create_dir_all(&dir)?;
            let contents = format!("{}\n", trimmed.replace("\r\n", "\n").trim_end());
            write_file_atomically(&path, contents.as_bytes())?.accept_best_effort_dir_sync();
            Ok(PromotionApplyResult {
                written_path: path,
                linked_claude_md: false,
            })
        }
    }
}

// ---------------------------------------------------------------------------
// What the tab shows.

#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct KnowledgeSnapshot {
    pub(crate) enabled: bool,
    pub(crate) entries: Vec<KnowledgeEntry>,
    pub(crate) promotions: HashMap<i64, PromotionRecord>,
    pub(crate) judge_calls_today: u32,
    pub(crate) failed: usize,
    pub(crate) last_report: Option<RunReport>,
    pub(crate) updated_at: Option<u64>,
}

pub(crate) fn knowledge_snapshot(
    root: &Path,
    project_id: Uuid,
    now: u64,
) -> Result<KnowledgeSnapshot> {
    let Some(database) =
        KnowledgeDatabase::open_existing(&knowledge_database_path(root, project_id))?
    else {
        return Ok(KnowledgeSnapshot::default());
    };
    Ok(KnowledgeSnapshot {
        enabled: database.enabled()?,
        entries: database.entries()?,
        promotions: database.promotions()?,
        judge_calls_today: database.judge_calls_on(utc_day(now))?,
        failed: database.failed_count()?,
        last_report: None,
        updated_at: database
            .meta("last_run_at")?
            .and_then(|value| value.parse().ok()),
    })
}

/// The map task (change 171): read the vectors and the saved layout, compute
/// the map for `entries`, and save the positions when the layout ran.
pub(crate) fn knowledge_map(
    root: &Path,
    project_id: Uuid,
    entries: &[KnowledgeEntry],
    previous: Option<&KnowledgeMap>,
    now: u64,
) -> Result<KnowledgeMap> {
    let Some(mut database) =
        KnowledgeDatabase::open_existing(&knowledge_database_path(root, project_id))?
    else {
        return Ok(compute_map(entries, &[], &[], previous, now).map);
    };
    let vectors = database.entry_vectors()?;
    let saved = database.saved_layout()?;
    let outcome = compute_map(entries, &vectors, &saved, previous, now);
    if let Some(positions) = &outcome.save {
        // The saved layout is derived data: a save that fails (a run holding
        // the writer past the busy timeout, a full disk) costs a fresh layout
        // next time, not the map computed now. The transaction leaves the
        // previous rows as they were.
        let _ = database.save_layout(positions);
    }
    Ok(outcome.map)
}

/// The schedule's job: every enabled project, one after another. `progress`
/// hears (project, conversations done, conversations this run will read).
#[allow(clippy::too_many_arguments)]
pub(crate) fn run_enabled_projects(
    root: &Path,
    projects: &[(Uuid, PathBuf)],
    embedder: &dyn Embedder,
    judge: &dyn Judge,
    list_sessions: &dyn Fn(&Path) -> Vec<CliSession>,
    now: u64,
    limits: RunLimits,
    progress: &dyn Fn(Uuid, usize, usize),
) -> Vec<(Uuid, UiResult<KnowledgeSnapshot>)> {
    let mut results = Vec::new();
    for (project_id, path) in projects {
        let database_path = knowledge_database_path(root, *project_id);
        let result = (|| -> Result<Option<KnowledgeSnapshot>> {
            let Some(mut database) = KnowledgeDatabase::open_existing(&database_path)? else {
                return Ok(None);
            };
            if !database.enabled()? {
                return Ok(None);
            }
            let sessions = list_sessions(path);
            let report = run_project(
                &mut database,
                &sessions,
                embedder,
                judge,
                now,
                limits,
                &|done, total| progress(*project_id, done, total),
            )?;
            database.set_meta("last_run_at", &now.to_string())?;
            drop(database);
            let mut snapshot = knowledge_snapshot(root, *project_id, now)?;
            snapshot.last_report = Some(report);
            Ok(Some(snapshot))
        })();
        match result {
            Ok(Some(snapshot)) => results.push((*project_id, Ok(snapshot))),
            Ok(None) => {}
            Err(error) => results.push((*project_id, Err(error.to_string()))),
        }
    }
    results
}

// ---------------------------------------------------------------------------
// `Operon knowledge search "…"`.

/// Which project a directory belongs to: its git top level (or, without git,
/// the directory and its ancestors) against each project's path and worktrees.
pub(crate) fn project_for_directory(directory: &Path, projects: &[Project]) -> Option<Project> {
    // Not the 「未分類」 home folder (change 330) or a pathless project (change 410).
    let projects = folder_projects(projects).cloned().collect::<Vec<_>>();
    let canonical = |path: &Path| path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    let roots: Vec<PathBuf> = projects
        .iter()
        .map(|project| canonical(&project.path))
        .collect();
    // The nearest registered directory at or above this one, whether or not it
    // is a repository.
    let directory = canonical(directory);
    for ancestor in directory.ancestors() {
        if let Some(index) = roots.iter().position(|root| root == ancestor) {
            return Some(projects[index].clone());
        }
    }
    // A linked worktree outside the project's tree: its repository's worktree
    // list names it. Only a project that is itself its repository's top level
    // owns that list — a plain directory nested inside someone else's checkout
    // would otherwise claim every worktree of that checkout.
    let top_level = canonical(&git_top_level(&directory)?);
    projects.iter().zip(&roots).find_map(|(project, root)| {
        let owns_repository = git_top_level(root).is_some_and(|top| canonical(&top) == *root);
        (owns_repository && project_and_worktree_paths(root).contains(&top_level))
            .then(|| project.clone())
    })
}

fn git_top_level(directory: &Path) -> Option<PathBuf> {
    let mut command = git_command(directory);
    command.args(["rev-parse", "--show-toplevel"]);
    let output = run_command_with_timeout(&mut command, Duration::from_secs(5)).ok()?;
    output
        .status
        .success()
        .then(|| PathBuf::from(String::from_utf8_lossy(&output.stdout).trim()))
}

pub(crate) struct CliOutcome {
    pub(crate) code: i32,
    pub(crate) stdout: String,
    pub(crate) stderr: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SearchArguments {
    pub(crate) query: String,
    pub(crate) limit: usize,
    pub(crate) json: bool,
}

pub(crate) fn parse_search_arguments(arguments: &[String]) -> Option<SearchArguments> {
    let mut query = Vec::new();
    let mut limit = KNOWLEDGE_CLI_DEFAULT_LIMIT;
    let mut json = false;
    let mut iterator = arguments.iter();
    while let Some(argument) = iterator.next() {
        match argument.as_str() {
            "--json" => json = true,
            "--limit" => limit = iterator.next()?.parse().ok().filter(|limit| *limit > 0)?,
            other => query.push(other.to_owned()),
        }
    }
    let query = query.join(" ");
    (!query.trim().is_empty()).then_some(SearchArguments { query, limit, json })
}

pub(crate) fn knowledge_usage() -> String {
    tf!(
        "使い方: Operon {command} search \"検索語\" [--limit N] [--json]",
        command = KNOWLEDGE_CLI_SUBCOMMAND
    )
}

/// The agent-facing command, with every input passed in so the tests drive it
/// without a store, a model, or a working directory of their own.
pub(crate) fn knowledge_cli(
    arguments: &[String],
    directory: &Path,
    projects: &[Project],
    root: &Path,
    embedder: Option<&dyn Embedder>,
    now: u64,
) -> CliOutcome {
    let fail = |code: i32, message: String| CliOutcome {
        code,
        stdout: String::new(),
        stderr: format!("{message}\n"),
    };
    let Some((subcommand, rest)) = arguments.split_first() else {
        return fail(64, knowledge_usage());
    };
    if subcommand != KNOWLEDGE_SEARCH_SUBCOMMAND {
        return fail(64, knowledge_usage());
    }
    let Some(search) = parse_search_arguments(rest) else {
        return fail(64, knowledge_usage());
    };
    let Some(project) = project_for_directory(directory, projects) else {
        return fail(
            2,
            tf!(
                "{path} は Operon に登録されたプロジェクトではありません。",
                path = directory.display()
            ),
        );
    };
    let database =
        match KnowledgeDatabase::open_existing(&knowledge_database_path(root, project.id)) {
            Ok(Some(database)) => database,
            Ok(None) => return fail(2, not_enabled_message(&project)),
            Err(error) => return fail(1, error.to_string()),
        };
    match database.enabled() {
        Ok(true) => {}
        Ok(false) => return fail(2, not_enabled_message(&project)),
        Err(error) => return fail(1, error.to_string()),
    }
    let Some(embedder) = embedder else {
        return fail(
            3,
            tr("モデルが取得されていません。Operon の設定 › データと復旧 で取得してください。")
                .to_owned(),
        );
    };
    match database.model_matches() {
        Ok(true) => {}
        Ok(false) => {
            return fail(
                3,
                tr("ナレッジを新しいモデルで作り直しています。しばらくしてから、もう一度お試しください。")
                    .to_owned(),
            );
        }
        Err(error) => return fail(1, error.to_string()),
    }
    let hits = match search_entries(&database, embedder, &search.query, search.limit) {
        Ok(hits) => hits,
        Err(error) => return fail(1, error.to_string()),
    };
    let ids = hits.iter().map(|hit| hit.entry.id).collect::<Vec<_>>();
    let _ = database.record_references(&ids, now);
    let stdout = if search.json {
        let rows = hits
            .iter()
            .map(|hit| {
                serde_json::json!({
                    "kind": hit.entry.kind.key(),
                    "title": hit.entry.title,
                    "body": hit.entry.body,
                    "verified": hit.entry.verified,
                    "similarity": (hit.similarity * 1000.0).round() / 1000.0,
                    "sources": hit.entry.sources.iter().map(|source| serde_json::json!({
                        "cli": source.provider.agent(),
                        "session_id": source.session_id,
                        "transcript": source.transcript_path,
                    })).collect::<Vec<_>>(),
                })
            })
            .collect::<Vec<_>>();
        format!("{}\n", serde_json::Value::Array(rows))
    } else if hits.is_empty() {
        format!("{}\n", tr("一致するナレッジはありません。"))
    } else {
        hits.iter()
            .map(|hit| {
                format!(
                    "[{}] {} ({:.0}%)\n{}\n",
                    tf!(
                        "{kind} · {status}",
                        kind = hit.entry.kind.label(),
                        status = verified_label(hit.entry.verified)
                    ),
                    hit.entry.title,
                    hit.similarity * 100.0,
                    hit.entry.body
                )
            })
            .collect::<Vec<_>>()
            .join("\n")
    };
    CliOutcome {
        code: 0,
        stdout,
        stderr: String::new(),
    }
}

// ---------------------------------------------------------------------------
// `Operon knowledge brief`: what the SessionStart hook hands an agent (change 258).

struct BriefLineEntry<'a> {
    kind: KnowledgeKind,
    title: &'a str,
    verified: bool,
}

fn format_knowledge_brief<'a>(
    total_count: usize,
    top_entries: impl IntoIterator<Item = BriefLineEntry<'a>>,
    executable: &Path,
) -> Option<String> {
    if total_count == 0 {
        return None;
    }
    let command = format!(
        "{} {KNOWLEDGE_CLI_SUBCOMMAND} {KNOWLEDGE_SEARCH_SUBCOMMAND} \"<what you need>\" --json",
        shell_quote(&executable.display().to_string())
    );
    let mut brief = format!(
        "This project keeps {count} knowledge entries distilled from earlier agent conversations in it, \
         so that an agent does not re-derive what an earlier session already found.\n\
         Search it before investigating a cause, choosing an approach, or answering how this project works:\n\
         {command}\n\
         {verified} entries were confirmed by a test, command output, or the person; \
         check {unverified} ones before relying on them.\n\
         Entries worth knowing now:\n",
        count = total_count,
        verified = verified_label(true),
        unverified = verified_label(false),
    );
    let mut length = brief.chars().count();
    if length > KNOWLEDGE_BRIEF_MAX_CHARS {
        return None;
    }
    for entry in top_entries.into_iter().take(KNOWLEDGE_BRIEF_ENTRIES) {
        let line = format!(
            "- [{}] {}\n",
            tf!(
                "{kind} · {status}",
                kind = entry.kind.label(),
                status = verified_label(entry.verified)
            ),
            // One line per entry, whatever the judge wrote into a title.
            entry.title.split_whitespace().collect::<Vec<_>>().join(" ")
        );
        let line_length = line.chars().count();
        if length + line_length > KNOWLEDGE_BRIEF_MAX_CHARS {
            break;
        }
        length += line_length;
        brief.push_str(&line);
    }
    Some(brief)
}

/// The few lines an agent starts a session with: what the knowledge is for,
/// how to search it, and the titles worth knowing now — never a body, which
/// search returns on demand. `None` when there is nothing to tell, or when even
/// the header would not fit `KNOWLEDGE_BRIEF_MAX_CHARS`.
pub(crate) fn knowledge_brief(
    entries: &[KnowledgeEntry],
    executable: &Path,
    now: u64,
) -> Option<String> {
    if entries.is_empty() {
        return None;
    }
    let mut ranked: Vec<(&KnowledgeEntry, f64)> = entries
        .iter()
        .map(|entry| (entry, entry.freshness(now)))
        .collect();
    ranked.sort_by(|(a, a_fresh), (b, b_fresh)| {
        b.pinned
            .cmp(&a.pinned)
            .then(b.verified.cmp(&a.verified))
            .then(b_fresh.total_cmp(a_fresh))
    });
    format_knowledge_brief(
        entries.len(),
        ranked
            .into_iter()
            .take(KNOWLEDGE_BRIEF_ENTRIES)
            .map(|(entry, _)| BriefLineEntry {
                kind: entry.kind,
                title: &entry.title,
                verified: entry.verified,
            }),
        executable,
    )
}

struct BriefHeapItem {
    pinned: bool,
    verified: bool,
    fresh: f64,
    order: usize,
    kind: KnowledgeKind,
    title: String,
}

#[inline]
#[allow(clippy::too_many_arguments)]
fn brief_rank_cmp(
    a_pinned: bool,
    a_verified: bool,
    a_fresh: f64,
    a_order: usize,
    b_pinned: bool,
    b_verified: bool,
    b_fresh: f64,
    b_order: usize,
) -> std::cmp::Ordering {
    a_pinned
        .cmp(&b_pinned)
        .then_with(|| a_verified.cmp(&b_verified))
        .then_with(|| a_fresh.total_cmp(&b_fresh))
        .then_with(|| b_order.cmp(&a_order))
}

impl PartialEq for BriefHeapItem {
    fn eq(&self, other: &Self) -> bool {
        self.pinned == other.pinned
            && self.verified == other.verified
            && self.fresh.total_cmp(&other.fresh) == std::cmp::Ordering::Equal
            && self.order == other.order
    }
}

impl Eq for BriefHeapItem {}

impl PartialOrd for BriefHeapItem {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for BriefHeapItem {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        // Reverse order so BinaryHeap's max element is the worst item in top-K.
        brief_rank_cmp(
            other.pinned,
            other.verified,
            other.fresh,
            other.order,
            self.pinned,
            self.verified,
            self.fresh,
            self.order,
        )
    }
}

fn brief_read_only(
    path: &Path,
    executable: &Path,
    current_now: u64,
) -> rusqlite::Result<Option<String>> {
    let flags =
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX;
    let connection = rusqlite::Connection::open_with_flags(path, flags)?;
    connection.busy_timeout(Duration::from_secs(2))?;
    let _ = connection.execute_batch("PRAGMA mmap_size=67108864;");
    let mut meta_stmt = connection
        .prepare("SELECT key, value FROM meta WHERE key IN ('schema_version', 'enabled')")?;
    let mut meta_rows = meta_stmt.query([])?;
    let mut schema_version: Option<String> = None;
    let mut enabled: Option<String> = None;
    while let Some(row) = meta_rows.next()? {
        let key = row.get_ref(0)?.as_str()?;
        let value = row.get_ref(1)?.as_str()?;
        match key {
            "schema_version" => schema_version = Some(value.to_owned()),
            "enabled" => enabled = Some(value.to_owned()),
            _ => {}
        }
    }
    drop(meta_rows);
    drop(meta_stmt);
    if schema_version
        .as_deref()
        .is_some_and(|v| v.parse::<u32>().unwrap_or(u32::MAX) > KNOWLEDGE_SCHEMA_VERSION)
    {
        return Ok(None);
    }
    if enabled.as_deref() != Some("1") {
        return Ok(None);
    }

    let mut stmt = connection.prepare(
        "SELECT id, kind, title, created_at, reinforced_at, referenced_at,
                reference_count, recurrences, pinned, verified
         FROM entries ORDER BY id",
    )?;
    let mut rows = stmt.query([])?;
    let mut heap = std::collections::BinaryHeap::with_capacity(KNOWLEDGE_BRIEF_ENTRIES);
    let mut total_count = 0usize;
    while let Some(row) = rows.next()? {
        let created_at = row.get::<_, i64>(3)?.max(0) as u64;
        let reinforced_at = row.get::<_, i64>(4)?.max(0) as u64;
        let referenced_at = row.get::<_, i64>(5)?.max(0) as u64;
        let reference_count = row.get::<_, i64>(6)?.max(0) as u32;
        let recurrences = row.get::<_, i64>(7)?.max(0) as u32;
        let pinned = row.get::<_, i64>(8)? != 0;
        let verified = row.get::<_, i64>(9)? != 0;
        let fresh = freshness(
            created_at.max(reinforced_at).max(referenced_at),
            reference_count,
            recurrences,
            current_now,
        );
        let order = total_count;
        total_count += 1;
        let qualifies = heap.len() < KNOWLEDGE_BRIEF_ENTRIES
            || heap.peek().is_some_and(|worst: &BriefHeapItem| {
                brief_rank_cmp(
                    pinned,
                    verified,
                    fresh,
                    order,
                    worst.pinned,
                    worst.verified,
                    worst.fresh,
                    worst.order,
                ) == std::cmp::Ordering::Greater
            });
        if qualifies {
            let kind_str = row.get_ref(1)?.as_str()?;
            let title = row.get_ref(2)?.as_str()?.to_owned();
            let kind = KnowledgeKind::from_key(kind_str).unwrap_or(KnowledgeKind::Fact);
            if heap.len() == KNOWLEDGE_BRIEF_ENTRIES {
                heap.pop();
            }
            heap.push(BriefHeapItem {
                pinned,
                verified,
                fresh,
                order,
                kind,
                title,
            });
        }
    }
    if total_count == 0 {
        return Ok(None);
    }
    let mut ranked = heap.into_vec();
    ranked.sort_by(|a, b| {
        brief_rank_cmp(
            b.pinned, b.verified, b.fresh, b.order, a.pinned, a.verified, a.fresh, a.order,
        )
    });
    Ok(format_knowledge_brief(
        total_count,
        ranked.iter().map(|entry| BriefLineEntry {
            kind: entry.kind,
            title: &entry.title,
            verified: entry.verified,
        }),
        executable,
    ))
}

/// The brief for the project `directory` is in, as the SessionStart hook's JSON
/// answer, or nothing at all. The project is found by path alone — no `git`
/// call, so nothing here can hold a session start — and the store is opened
/// only if it exists; nothing is written and no reference is counted.
pub(crate) fn knowledge_brief_cli(
    directory: &Path,
    projects: &[Project],
    root: &Path,
    executable: &Path,
) -> CliOutcome {
    let brief = project_containing(directory, projects).and_then(|project| {
        let path = knowledge_database_path(root, project.id);
        if !path.is_file() {
            return None;
        }
        let current_now = now();
        match brief_read_only(&path, executable, current_now) {
            Ok(result) => result,
            Err(_) => KnowledgeDatabase::open_existing(&path)
                .ok()
                .flatten()
                .filter(|database| database.enabled().unwrap_or(false))
                .and_then(|database| database.entries().ok())
                .and_then(|entries| knowledge_brief(&entries, executable, current_now)),
        }
    });
    let stdout = brief.map_or_else(String::new, |brief| {
        format!(
            "{}\n",
            serde_json::json!({
                "hookSpecificOutput": {
                    "hookEventName": "SessionStart",
                    "additionalContext": brief,
                }
            })
        )
    });
    CliOutcome {
        code: 0,
        stdout,
        stderr: String::new(),
    }
}

/// The registered project whose folder holds `directory`, by path alone.
fn project_containing<'a>(directory: &Path, projects: &'a [Project]) -> Option<&'a Project> {
    let canonical = |path: &Path| path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    // Not the 「未分類」 home folder (change 330) or a pathless project (change 410).
    let roots: Vec<(&Project, PathBuf)> = folder_projects(projects)
        .map(|project| (project, canonical(&project.path)))
        .collect();
    let directory = canonical(directory);
    directory.ancestors().find_map(|ancestor| {
        roots
            .iter()
            .find(|(_, root)| root == ancestor)
            .map(|(project, _)| *project)
    })
}

/// `work`'s answer, or `None` when it has not answered within `seconds`. The
/// thread is left behind on a timeout: the caller is a command about to exit.
pub(crate) fn bounded<T: Send + 'static>(
    seconds: u64,
    work: impl FnOnce() -> T + Send + 'static,
) -> Option<T> {
    let (sender, receiver) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = sender.send(work());
    });
    receiver.recv_timeout(Duration::from_secs(seconds)).ok()
}

fn run_brief_cli() -> i32 {
    let outcome = bounded(KNOWLEDGE_BRIEF_SECONDS, || {
        let directory = std::env::current_dir().ok()?;
        let executable = std::env::current_exe().ok()?;
        let projects = load_store(&app_data_file()).ok()?.projects;
        Some(knowledge_brief_cli(
            &directory,
            &projects,
            &knowledge_root(),
            &executable,
        ))
    })
    .flatten();
    if let Some(outcome) = outcome {
        print!("{}", outcome.stdout);
    }
    0
}

fn not_enabled_message(project: &Project) -> String {
    tf!(
        "{name} ではナレッジの収集が有効になっていません。Operon のプロジェクト › ナレッジ で有効にしてください。",
        name = project.name
    )
}

/// The entry `src/main.rs` calls when the first argument is
/// `KNOWLEDGE_CLI_SUBCOMMAND`. Opens no window and takes no instance lock; it
/// reads the store read-only and writes only reference counts.
pub(crate) fn run_cli(arguments: &[String]) -> i32 {
    // Before anything that looks up the model: the brief runs at every
    // session start and needs none.
    if arguments.first().map(String::as_str) == Some(KNOWLEDGE_BRIEF_SUBCOMMAND) {
        return run_brief_cli();
    }
    if let [subcommand, fixture] = arguments {
        if subcommand != KNOWLEDGE_EMBED_GOLDEN_SUBCOMMAND {
            return run_search_cli(arguments);
        }
        let embedder = SharedEmbedder::installed();
        let (code, report) = embed_golden(
            Path::new(fixture),
            embedder.as_ref().map(|embedder| embedder as &dyn Embedder),
        );
        print!("{report}");
        return code;
    }
    run_search_cli(arguments)
}

fn run_search_cli(arguments: &[String]) -> i32 {
    let directory = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let projects = match load_store(&app_data_file()) {
        Ok(store) => store.projects,
        Err(error) => {
            eprintln!("{error}");
            return 1;
        }
    };
    let embedder = SharedEmbedder::installed();
    let outcome = knowledge_cli(
        arguments,
        &directory,
        &projects,
        &knowledge_root(),
        embedder.as_ref().map(|embedder| embedder as &dyn Embedder),
        now(),
    );
    print!("{}", outcome.stdout);
    eprint!("{}", outcome.stderr);
    outcome.code
}
