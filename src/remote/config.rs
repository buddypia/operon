use crate::remote::crypto::{decode_b64url, encode_b64url};
use crate::*;
use p256::elliptic_curve::zeroize::Zeroize;
use std::fmt;

const REMOTE_DIR_NAME: &str = "remote";
const REMOTE_SETTINGS_FILE: &str = "settings.json";
const REMOTE_IDENTITY_FILE: &str = "identity.json";
const REMOTE_AUDIT_FILE: &str = "audit.jsonl";
const REMOTE_AUDIT_ROTATED_FILE: &str = "audit.jsonl.1";
const REMOTE_AUDIT_MAX_BYTES: u64 = 5 * 1024 * 1024;
const REMOTE_SETTINGS_SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum RemotePermissionMode {
    /// The default: a lost or stolen phone that is still paired can read, but
    /// cannot type into an agent or approve anything until the person raises
    /// the mode at this Mac. Settings that already name a mode keep it.
    #[default]
    ReadOnly,
    ChatAndApprove,
    FullControl,
}

impl RemotePermissionMode {
    pub(crate) fn all() -> [Self; 3] {
        [Self::ReadOnly, Self::ChatAndApprove, Self::FullControl]
    }

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::ReadOnly => tr("読み取り専用"),
            Self::ChatAndApprove => tr("対話と承認"),
            Self::FullControl => tr("フル操作"),
        }
    }

    pub(crate) fn summary(self) -> &'static str {
        match self {
            Self::ReadOnly => tr("セッション状態・会話履歴・ターミナル出力の閲覧のみ許可します。"),
            Self::ChatAndApprove => {
                tr("閲覧に加えて、既存セッションへのプロンプト送信と承認/拒否操作を許可します。")
            }
            Self::FullControl => {
                tr("対話と承認に加えて、任意のキー入力、ターミナルのリサイズ、セッションの開始・停止・再起動・アーカイブ、プロジェクトとグループの追加を許可します。")
            }
        }
    }

    pub(crate) fn allows_chat_and_approve(self) -> bool {
        matches!(self, Self::ChatAndApprove | Self::FullControl)
    }

    pub(crate) fn allows_full_control(self) -> bool {
        matches!(self, Self::FullControl)
    }
}

/// The secret one paired device shares with this Mac (change 459), in base64url.
/// Settings and bridge events print their devices, so it never prints itself.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub(crate) struct ResumeSecret(String);

impl ResumeSecret {
    pub(crate) fn from_bytes(secret: &[u8; 32]) -> Self {
        Self(encode_b64url(secret))
    }

    pub(crate) fn to_bytes(&self) -> Result<[u8; 32]> {
        let mut raw = decode_b64url(&self.0)?;
        let secret = <[u8; 32]>::try_from(raw.as_slice());
        raw.zeroize();
        secret.map_err(|_| anyhow!("resume secret must be 32 bytes"))
    }
}

impl fmt::Debug for ResumeSecret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("[REDACTED]")
    }
}

impl Drop for ResumeSecret {
    fn drop(&mut self) {
        self.0.zeroize();
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct PairedDevice {
    pub(crate) client_id: Uuid,
    pub(crate) name: String,
    pub(crate) public_key_b64: String,
    pub(crate) paired_at: u64,
    #[serde(default)]
    pub(crate) last_seen_at: Option<u64>,
    #[serde(default)]
    pub(crate) revoked: bool,
    /// None for a device paired before change 459: it keeps connecting with the
    /// older keys until it scans a new QR code.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) resume_secret: Option<ResumeSecret>,
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct RemoteSettings {
    #[serde(default = "remote_settings_schema_version")]
    pub(crate) schema_version: u32,
    #[serde(default)]
    pub(crate) enabled: bool,
    #[serde(default)]
    pub(crate) relay_url: String,
    #[serde(default)]
    pub(crate) relay_deploy_token: String,
    #[serde(default)]
    pub(crate) permission_mode: RemotePermissionMode,
    #[serde(default)]
    pub(crate) paired_devices: Vec<PairedDevice>,
    #[serde(default = "default_redact_secrets")]
    pub(crate) redact_secrets: bool,
}

impl fmt::Debug for RemoteSettings {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RemoteSettings")
            .field("schema_version", &self.schema_version)
            .field("enabled", &self.enabled)
            .field("relay_url", &self.relay_url)
            .field(
                "relay_deploy_token",
                if self.relay_deploy_token.is_empty() {
                    &""
                } else {
                    &"[REDACTED]"
                },
            )
            .field("permission_mode", &self.permission_mode)
            .field("paired_devices", &self.paired_devices)
            .field("redact_secrets", &self.redact_secrets)
            .finish()
    }
}

fn default_redact_secrets() -> bool {
    true
}

fn remote_settings_schema_version() -> u32 {
    REMOTE_SETTINGS_SCHEMA_VERSION
}

impl Default for RemoteSettings {
    fn default() -> Self {
        Self {
            schema_version: REMOTE_SETTINGS_SCHEMA_VERSION,
            enabled: false,
            relay_url: String::new(),
            relay_deploy_token: String::new(),
            permission_mode: RemotePermissionMode::default(),
            paired_devices: Vec::new(),
            redact_secrets: true,
        }
    }
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct HostIdentity {
    pub(crate) host_id: Uuid,
    pub(crate) channel_id: String,
    pub(crate) host_token: String,
    pub(crate) signing_key_b64: String,
    pub(crate) public_key_b64: String,
}

impl fmt::Debug for HostIdentity {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("HostIdentity")
            .field("host_id", &self.host_id)
            .field("channel_id", &self.channel_id)
            .field("host_token", &"[REDACTED]")
            .field("signing_key_b64", &"[REDACTED]")
            .field("public_key_b64", &self.public_key_b64)
            .finish()
    }
}

impl Drop for HostIdentity {
    fn drop(&mut self) {
        self.host_token.zeroize();
        self.signing_key_b64.zeroize();
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct AuditEntry {
    pub(crate) timestamp: u64,
    pub(crate) client_id: String,
    pub(crate) device_name: String,
    pub(crate) action: String,
    #[serde(default)]
    pub(crate) target_session: Option<String>,
    pub(crate) allowed: bool,
    pub(crate) detail: String,
}

pub(crate) fn remote_dir(data_file: &Path) -> PathBuf {
    data_file
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .join(REMOTE_DIR_NAME)
}

pub(crate) fn remote_settings_path(data_file: &Path) -> PathBuf {
    remote_dir(data_file).join(REMOTE_SETTINGS_FILE)
}

pub(crate) fn remote_identity_path(data_file: &Path) -> PathBuf {
    remote_dir(data_file).join(REMOTE_IDENTITY_FILE)
}

pub(crate) fn remote_audit_path(data_file: &Path) -> PathBuf {
    remote_dir(data_file).join(REMOTE_AUDIT_FILE)
}

pub(crate) fn ensure_private_dir(dir: &Path) -> Result<()> {
    fs::create_dir_all(dir)?;
    #[cfg(unix)]
    fs::set_permissions(dir, fs::Permissions::from_mode(0o700))?;
    Ok(())
}

pub(crate) fn write_private_file_atomically(path: &Path, contents: &[u8]) -> Result<()> {
    let parent = path
        .parent()
        .ok_or_else(|| anyhow!("remote file has no parent directory"))?;
    ensure_private_dir(parent)?;
    let temporary = parent.join(format!(
        ".{}.tmp-{}",
        path.file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("remote.json"),
        Uuid::new_v4()
    ));
    let outcome = (|| -> Result<()> {
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        options.mode(0o600);
        let mut file = options.open(&temporary)?;
        file.write_all(contents)?;
        file.sync_all()?;
        drop(file);
        #[cfg(unix)]
        fs::set_permissions(&temporary, fs::Permissions::from_mode(0o600))?;
        fs::rename(&temporary, path)?;
        if let Ok(dir) = fs::File::open(parent) {
            let _ = dir.sync_all();
        }
        Ok(())
    })();
    if outcome.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    outcome
}

pub(crate) fn load_remote_settings(data_file: &Path) -> RemoteSettings {
    let path = remote_settings_path(data_file);
    let Ok(bytes) = fs::read(&path) else {
        return RemoteSettings::default();
    };
    serde_json::from_slice(&bytes).unwrap_or_default()
}

pub(crate) fn save_remote_settings(data_file: &Path, settings: &RemoteSettings) -> Result<()> {
    let path = remote_settings_path(data_file);
    let encoded = serde_json::to_string_pretty(settings)?;
    write_private_file_atomically(&path, format!("{encoded}\n").as_bytes())
}

pub(crate) fn load_or_create_host_identity(data_file: &Path) -> Result<HostIdentity> {
    let path = remote_identity_path(data_file);
    if let Ok(bytes) = fs::read(&path) {
        if let Ok(identity) = serde_json::from_slice::<HostIdentity>(&bytes) {
            if is_hex_64(&identity.channel_id)
                && is_hex_64(&identity.host_token)
                && identity.signing_key().is_ok()
            {
                return Ok(identity);
            }
        }
    }
    let identity = HostIdentity::generate();
    let encoded = serde_json::to_string_pretty(&identity)?;
    write_private_file_atomically(&path, format!("{encoded}\n").as_bytes())?;
    Ok(identity)
}

pub(crate) fn append_audit_entry(data_file: &Path, entry: &AuditEntry) -> Result<()> {
    let path = remote_audit_path(data_file);
    let parent = path
        .parent()
        .ok_or_else(|| anyhow!("audit file has no parent directory"))?;
    ensure_private_dir(parent)?;
    if let Ok(metadata) = fs::metadata(&path) {
        if metadata.len() >= REMOTE_AUDIT_MAX_BYTES {
            let rotated = parent.join(REMOTE_AUDIT_ROTATED_FILE);
            let _ = fs::rename(&path, &rotated);
        }
    }
    let mut line = serde_json::to_string(entry)?;
    line.push('\n');
    let mut options = OpenOptions::new();
    options.create(true).append(true);
    #[cfg(unix)]
    options.mode(0o600);
    let mut file = options.open(&path)?;
    file.write_all(line.as_bytes())?;
    #[cfg(unix)]
    fs::set_permissions(&path, fs::Permissions::from_mode(0o600))?;
    Ok(())
}

pub(crate) fn read_recent_audit_entries(data_file: &Path, limit: usize) -> Vec<AuditEntry> {
    if limit == 0 {
        return Vec::new();
    }
    let path = remote_audit_path(data_file);
    let Ok(text) = fs::read_to_string(&path) else {
        return Vec::new();
    };
    let mut entries: Vec<AuditEntry> = text
        .lines()
        .filter_map(|line| serde_json::from_str::<AuditEntry>(line).ok())
        .collect();
    if entries.len() > limit {
        entries.drain(..entries.len() - limit);
    }
    entries.reverse();
    entries
}

pub(crate) fn validate_relay_url(raw: &str) -> Result<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(anyhow!(tr("リレー URL を入力してください。")));
    }
    if trimmed.chars().any(char::is_control) || trimmed.contains(char::is_whitespace) {
        return Err(anyhow!(tr("リレー URL に空白や制御文字は含められません。")));
    }
    if trimmed.contains('?') || trimmed.contains('#') {
        return Err(anyhow!(tr(
            "リレー URL にクエリ文字列やフラグメントは含められません。"
        )));
    }
    let (scheme, rest) = if let Some(rest) = trimmed.strip_prefix("https://") {
        ("https", rest)
    } else if let Some(rest) = trimmed.strip_prefix("http://") {
        ("http", rest)
    } else {
        return Err(anyhow!(tr(
            "リレー URL は https:// で始める必要があります。"
        )));
    };
    let (authority, path) = match rest.split_once('/') {
        Some((auth, p)) => (auth, Some(p)),
        None => (rest, None),
    };
    if authority.is_empty() || authority.contains('@') {
        return Err(anyhow!(tr(
            "リレー URL のホストが不正か、埋め込み認証情報が含まれています。"
        )));
    }
    let host = extract_authority_host(authority)?;
    if scheme == "http" && !is_loopback_host(&host) {
        return Err(anyhow!(tr(
            "リモートのリレーには https:// を使用してください（http:// はローカル開発専用です）。"
        )));
    }
    let normalized_path = match path {
        Some(p) => {
            let trimmed_p = p.trim_end_matches('/');
            if trimmed_p.is_empty() {
                String::new()
            } else {
                format!("/{trimmed_p}")
            }
        }
        None => String::new(),
    };
    Ok(format!("{scheme}://{authority}{normalized_path}"))
}

fn extract_authority_host(authority: &str) -> Result<String> {
    if let Some(rest) = authority.strip_prefix('[') {
        let Some((ipv6, port_part)) = rest.split_once(']') else {
            return Err(anyhow!(tr("リレー URL の IPv6 ホストが不正です。")));
        };
        if ipv6.is_empty() {
            return Err(anyhow!(tr("リレー URL のホストが空です。")));
        }
        if !port_part.is_empty() {
            validate_port_suffix(port_part)?;
        }
        return Ok(format!("[{ipv6}]"));
    }
    let (host, port_part) = match authority.split_once(':') {
        Some((h, p)) => (h, Some(p)),
        None => (authority, None),
    };
    if host.is_empty() || host.contains(':') {
        return Err(anyhow!(tr("リレー URL のホストが不正です。")));
    }
    if let Some(port) = port_part {
        if port.is_empty() || port.parse::<u16>().is_err() {
            return Err(anyhow!(tr("リレー URL のポートが不正です。")));
        }
    }
    Ok(host.to_ascii_lowercase())
}

fn validate_port_suffix(port_part: &str) -> Result<()> {
    let Some(port) = port_part.strip_prefix(':') else {
        return Err(anyhow!(tr("リレー URL のポートが不正です。")));
    };
    if port.is_empty() || port.parse::<u16>().is_err() {
        return Err(anyhow!(tr("リレー URL のポートが不正です。")));
    }
    Ok(())
}

fn is_loopback_host(host: &str) -> bool {
    matches!(host, "127.0.0.1" | "localhost" | "[::1]")
}

pub(crate) fn relay_host_ws_url(relay_url: &str, channel_id: &str) -> Result<String> {
    if !is_hex_64(channel_id) {
        return Err(anyhow!("channel_id must be 64 lowercase hex characters"));
    }
    let clean = validate_relay_url(relay_url)?;
    let ws_base = if let Some(rest) = clean.strip_prefix("https://") {
        format!("wss://{rest}")
    } else if let Some(rest) = clean.strip_prefix("http://") {
        format!("ws://{rest}")
    } else {
        return Err(anyhow!("unsupported relay scheme"));
    };
    Ok(format!("{ws_base}/ws/host/{channel_id}"))
}

pub(crate) fn is_hex_64(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

pub(crate) fn host_display_name() -> String {
    std::env::var("COMPUTERNAME")
        .or_else(|_| std::env::var("HOSTNAME"))
        .ok()
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "Mac".to_owned())
}
