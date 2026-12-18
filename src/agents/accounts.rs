//! Which login or API credential a session runs under.
//!
//! Supported CLIs (`claude`, `codex`, `grok`, `opencode`, `gemini`) can each
//! carry multiple named accounts:
//! - **Plan accounts** point the CLI at an isolated directory (`CLAUDE_CONFIG_DIR`,
//!   `CODEX_HOME`, `GROK_HOME`, or `XDG_CONFIG_HOME` / `XDG_DATA_HOME` /
//!   `XDG_STATE_HOME` for OpenCode) and explicitly unset that CLI's ambient API
//!   key variable so subscription billing is never hijacked by a shell key.
//! - **API accounts** inject an API key from macOS Keychain or a named
//!   environment variable without ever writing a secret to disk.
//!
//! Accounts can also be bound (and optionally locked) to a project or project
//! group so work and personal projects never cross accounts.

use crate::*;

/// How an account authenticates with its CLI.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "snake_case")]
pub(crate) enum AccountAuthMode {
    /// Subscription / Plan login isolated inside `path`.
    #[default]
    Plan,
    /// API key authentication (key lives in macOS Keychain or an env var, never JSON).
    Api,
}

/// Visual icon badge chosen for an account, rendered on tabs, session rows, and
/// terminal pane headers.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "snake_case")]
pub(crate) enum AccountBadge {
    #[default]
    User,
    Work,
    Personal,
    Api,
    Team,
    Star,
    Shield,
}

impl AccountBadge {
    pub(crate) const ALL: [Self; 7] = [
        Self::User,
        Self::Work,
        Self::Personal,
        Self::Api,
        Self::Team,
        Self::Star,
        Self::Shield,
    ];

    pub(crate) fn icon(self) -> &'static str {
        match self {
            Self::User => ICON_ACCOUNT_USER,
            Self::Work => ICON_ACCOUNT_WORK,
            Self::Personal => ICON_ACCOUNT_PERSONAL,
            Self::Api => ICON_ACCOUNT_API,
            Self::Team => ICON_ACCOUNT_TEAM,
            Self::Star => ICON_ACCOUNT_STAR,
            Self::Shield => ICON_ACCOUNT_SHIELD,
        }
    }

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::User => tr("標準"),
            Self::Work => tr("仕事"),
            Self::Personal => tr("個人"),
            Self::Api => tr("API"),
            Self::Team => tr("チーム"),
            Self::Star => tr("お気に入り"),
            Self::Shield => tr("保護"),
        }
    }
}

/// Accent colour for an account badge, resolved against the active theme palette.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "snake_case")]
pub(crate) enum AccountColor {
    #[default]
    None,
    Blue,
    Green,
    Amber,
    Purple,
    Coral,
    Teal,
}

impl AccountColor {
    pub(crate) const ALL: [Self; 7] = [
        Self::None,
        Self::Blue,
        Self::Green,
        Self::Amber,
        Self::Purple,
        Self::Coral,
        Self::Teal,
    ];

    pub(crate) fn resolve(self, palette: &Palette) -> Color32 {
        match self {
            Self::None => palette.text_muted,
            Self::Blue => Color32::from_rgb(0x4C, 0x8D, 0xF6),
            Self::Green => Color32::from_rgb(0x3B, 0xB2, 0x73),
            Self::Amber => Color32::from_rgb(0xE6, 0x9F, 0x2B),
            Self::Purple => Color32::from_rgb(0x9B, 0x6B, 0xE6),
            Self::Coral => Color32::from_rgb(0xE8, 0x66, 0x5A),
            Self::Teal => Color32::from_rgb(0x2B, 0xB5, 0xB0),
        }
    }

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::None => tr("自動"),
            Self::Blue => tr("ブルー"),
            Self::Green => tr("グリーン"),
            Self::Amber => tr("アンバー"),
            Self::Purple => tr("パープル"),
            Self::Coral => tr("コーラル"),
            Self::Teal => tr("ティール"),
        }
    }
}

/// One login or API profile, as this application knows it.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub(crate) struct AgentAccount {
    pub(crate) id: Uuid,
    /// The agent kind, as the store spells it — `"codex"`, `"claude"`,
    /// `"gemini"`, `"opencode"`, or `"grok"`.
    pub(crate) agent: String,
    pub(crate) name: String,
    /// Config/login directory for `Plan` accounts (optional for `Api` accounts).
    #[serde(default)]
    pub(crate) path: PathBuf,
    #[serde(default)]
    pub(crate) auth_mode: AccountAuthMode,
    /// For `Api` accounts: target environment variable passed to the CLI
    /// (e.g. `ANTHROPIC_API_KEY`). Empty defaults to `default_api_key_env(&agent)`.
    #[serde(default)]
    pub(crate) api_key_env: String,
    /// For `Api` accounts: optional source environment variable name to read the
    /// key from (e.g. `ANTHROPIC_API_KEY_WORK`). Empty with `use_keychain == false`
    /// uses the ambient target environment variable as-is.
    #[serde(default)]
    pub(crate) source_env: String,
    /// For `Api` accounts: whether the key is stored in macOS Keychain under
    /// `com.buddypia.operon.account.<id>`.
    #[serde(default)]
    pub(crate) use_keychain: bool,
    #[serde(default)]
    pub(crate) badge: AccountBadge,
    #[serde(default)]
    pub(crate) color: AccountColor,
}

impl AgentAccount {
    pub(crate) fn is_plan(&self) -> bool {
        self.auth_mode == AccountAuthMode::Plan
    }

    pub(crate) fn is_api(&self) -> bool {
        self.auth_mode == AccountAuthMode::Api
    }

    pub(crate) fn effective_api_key_env(&self) -> Option<&'static str> {
        let trimmed = self.api_key_env.trim();
        if !trimmed.is_empty() {
            known_api_key_env(trimmed)
        } else {
            default_api_key_env(&self.agent)
        }
    }

    pub(crate) fn badge_icon(&self) -> &'static str {
        if self.badge == AccountBadge::User && self.is_api() {
            ICON_ACCOUNT_API
        } else {
            self.badge.icon()
        }
    }

    pub(crate) fn mode_tag(&self) -> &'static str {
        match self.auth_mode {
            AccountAuthMode::Plan => "Plan",
            AccountAuthMode::Api => "API",
        }
    }

    /// Compact label for menus and chips: `"<icon> <name> (Plan|API)"`.
    pub(crate) fn menu_label(&self) -> String {
        format!("{} {} ({})", self.badge_icon(), self.name, self.mode_tag())
    }
}

/// Which session ran under which account.
///
/// Reopening a conversation has to reopen it under the login that had it: a
/// work conversation resumed under a personal account is either a refusal from
/// the provider or, worse, a second conversation nobody meant to start.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub(crate) struct SessionAccount {
    pub(crate) session: Uuid,
    pub(crate) account: Uuid,
}

/// Where an account binding applies: an individual project or a project group.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "snake_case")]
pub(crate) enum AccountBindingScope {
    Project(Uuid),
    Group(Uuid),
}

/// Which account a project or project group uses for one CLI, and whether
/// switching away from it is blocked.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub(crate) struct AccountBinding {
    pub(crate) scope: AccountBindingScope,
    pub(crate) agent: String,
    /// `Some(id)` binds to a registered account; `None` explicitly binds to
    /// the machine's own login.
    #[serde(default)]
    pub(crate) account: Option<Uuid>,
    /// When `true`, launching `agent` inside this scope refuses any other
    /// account.
    #[serde(default)]
    pub(crate) locked: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub(crate) struct AgentAccounts {
    #[serde(default)]
    pub(crate) accounts: Vec<AgentAccount>,
    #[serde(default)]
    pub(crate) sessions: Vec<SessionAccount>,
    #[serde(default)]
    pub(crate) bindings: Vec<AccountBinding>,
}

/// The primary directory variable this agent reads to locate its Plan login,
/// or `None` for an agent that has no isolated config directory variable.
pub(crate) fn account_variable(agent: &str) -> Option<&'static str> {
    match agent {
        "claude" => Some(CLAUDE_ACCOUNT_ENV),
        "codex" => Some(CODEX_ACCOUNT_ENV),
        "grok" => Some(GROK_ACCOUNT_ENV),
        "opencode" => Some(OPENCODE_CONFIG_ENV),
        _ => None,
    }
}

/// Whether this agent supports isolated Plan login directories.
pub(crate) fn agent_supports_plan_accounts(agent: &str) -> bool {
    account_variable(agent).is_some()
}

/// The default API key environment variable for this agent.
pub(crate) fn default_api_key_env(agent: &str) -> Option<&'static str> {
    match agent {
        "claude" => Some(CLAUDE_API_KEY_ENV),
        "codex" => Some(CODEX_API_KEY_ENV),
        "gemini" => Some(GEMINI_API_KEY_ENV),
        "grok" => Some(GROK_API_KEY_ENV),
        "opencode" => Some(CODEX_API_KEY_ENV),
        _ => None,
    }
}

/// Supported API key target environment variable names.
pub(crate) const SUPPORTED_API_KEY_ENVS: &[&str] = &[
    CLAUDE_API_KEY_ENV,
    CODEX_API_KEY_ENV,
    GEMINI_API_KEY_ENV,
    GROK_API_KEY_ENV,
    OPENROUTER_API_KEY_ENV,
    GOOGLE_API_KEY_ENV,
    AZURE_OPENAI_API_KEY_ENV,
];

pub(crate) fn known_api_key_env(name: &str) -> Option<&'static str> {
    SUPPORTED_API_KEY_ENVS
        .iter()
        .copied()
        .find(|known| *known == name)
}

/// Whether this agent supports named accounts (Plan login or API key).
pub(crate) fn agent_supports_accounts(agent: &str) -> bool {
    agent_supports_plan_accounts(agent) || default_api_key_env(agent).is_some()
}

/// Interactive CLI command used to log in to a Plan profile.
pub(crate) fn agent_login_command(agent: &str) -> Option<&'static str> {
    match agent {
        "claude" => Some("claude"),
        "codex" => Some("codex login"),
        "grok" => Some("grok login"),
        "opencode" => Some("opencode auth login"),
        "gemini" => Some("agy login"),
        _ => None,
    }
}

/// Subdirectory where Operon stores managed Plan profiles created from Settings.
pub(crate) fn managed_account_dir(data_file: &Path, agent: &str, id: Uuid) -> PathBuf {
    data_file
        .parent()
        .unwrap_or(Path::new("."))
        .join(MANAGED_ACCOUNTS_DIRECTORY)
        .join(agent)
        .join(id.to_string())
}

/// Creates a managed Plan profile directory on disk (including XDG subdirs for OpenCode).
pub(crate) fn prepare_managed_plan_dir(data_file: &Path, agent: &str, id: Uuid) -> Result<PathBuf> {
    let dir = managed_account_dir(data_file, agent, id);
    fs::create_dir_all(&dir)?;
    if agent == "opencode" {
        fs::create_dir_all(dir.join("config"))?;
        fs::create_dir_all(dir.join("data"))?;
        fs::create_dir_all(dir.join("state"))?;
    }
    Ok(dir)
}

impl AgentAccounts {
    pub(crate) fn get(&self, id: Uuid) -> Option<&AgentAccount> {
        self.accounts.iter().find(|account| account.id == id)
    }

    pub(crate) fn for_agent(&self, agent: &str) -> Vec<&AgentAccount> {
        self.accounts
            .iter()
            .filter(|account| account.agent == agent)
            .collect()
    }

    pub(crate) fn account_of_session(&self, session: Uuid) -> Option<Uuid> {
        self.sessions
            .iter()
            .find(|record| record.session == session)
            .map(|record| record.account)
    }

    /// Remember which login a session ran under, replacing any earlier answer
    /// for the same session. `None` forgets it, which is what launching under
    /// the machine's own login means.
    pub(crate) fn remember_session(&mut self, session: Uuid, account: Option<Uuid>) {
        self.sessions.retain(|record| record.session != session);
        if let Some(account) = account {
            self.sessions.push(SessionAccount { session, account });
        }
    }

    /// Direct binding on a specific project or project group.
    pub(crate) fn binding_for(
        &self,
        scope: AccountBindingScope,
        agent: &str,
    ) -> Option<&AccountBinding> {
        self.bindings
            .iter()
            .find(|binding| binding.scope == scope && binding.agent == agent)
    }

    /// Effective binding for `(project_id, group_id, agent)`.
    /// A project-level binding takes precedence over a group-level binding.
    pub(crate) fn resolve_binding(
        &self,
        project_id: Uuid,
        group_id: Option<Uuid>,
        agent: &str,
    ) -> Option<&AccountBinding> {
        self.binding_for(AccountBindingScope::Project(project_id), agent)
            .or_else(|| {
                group_id
                    .and_then(|group| self.binding_for(AccountBindingScope::Group(group), agent))
            })
            .filter(|binding| {
                binding
                    .account
                    .is_none_or(|id| self.get(id).is_some_and(|acc| acc.agent == agent))
            })
    }

    /// Create or update a binding for `(scope, agent)`.
    pub(crate) fn set_binding(
        &mut self,
        scope: AccountBindingScope,
        agent: &str,
        account: Option<Uuid>,
        locked: bool,
    ) {
        self.bindings
            .retain(|binding| !(binding.scope == scope && binding.agent == agent));
        self.bindings.push(AccountBinding {
            scope,
            agent: agent.to_owned(),
            account,
            locked,
        });
    }

    /// Remove a binding for `(scope, agent)`.
    pub(crate) fn clear_binding(&mut self, scope: AccountBindingScope, agent: &str) {
        self.bindings
            .retain(|binding| !(binding.scope == scope && binding.agent == agent));
    }

    /// Enforce any locked project/group binding for a launch.
    pub(crate) fn validate_launch_account(
        &self,
        project_id: Uuid,
        group_id: Option<Uuid>,
        agent: &str,
        chosen: Option<Uuid>,
    ) -> std::result::Result<(), String> {
        let Some(binding) = self.resolve_binding(project_id, group_id, agent) else {
            return Ok(());
        };
        if !binding.locked || binding.account == chosen {
            return Ok(());
        }
        let expected = binding
            .account
            .and_then(|id| self.get(id))
            .map(|account| account.name.clone())
            .unwrap_or_else(|| tr("このマシン").to_owned());
        Err(tf!(
            "このプロジェクトはアカウント「{name}」に固定されています。",
            name = expected
        ))
    }

    /// Drop what nothing points at any more: a record for a session that is no
    /// longer in the store, and a record for an account that has been removed.
    /// Without this the file is append-only for the life of the machine.
    pub(crate) fn prune(&mut self, live_sessions: &[Uuid]) {
        let accounts = self
            .accounts
            .iter()
            .map(|account| account.id)
            .collect::<Vec<_>>();
        self.sessions.retain(|record| {
            live_sessions.contains(&record.session) && accounts.contains(&record.account)
        });
        self.bindings.retain(|binding| {
            binding
                .account
                .is_none_or(|account_id| accounts.contains(&account_id))
        });
    }
}

/// Directory isolation environment variables for an account whose `path` is set.
fn account_directory_variables(account: &AgentAccount) -> Vec<(&'static str, String)> {
    if account.path.as_os_str().is_empty() {
        return Vec::new();
    }
    match account.agent.as_str() {
        "claude" => vec![(CLAUDE_ACCOUNT_ENV, account.path.display().to_string())],
        "codex" => vec![(CODEX_ACCOUNT_ENV, account.path.display().to_string())],
        "grok" => vec![(GROK_ACCOUNT_ENV, account.path.display().to_string())],
        "opencode" => vec![
            (
                OPENCODE_CONFIG_ENV,
                account.path.join("config").display().to_string(),
            ),
            (
                OPENCODE_DATA_ENV,
                account.path.join("data").display().to_string(),
            ),
            (
                OPENCODE_STATE_ENV,
                account.path.join("state").display().to_string(),
            ),
        ],
        _ => Vec::new(),
    }
}

/// The `KEY=VALUE` pairs a launch under this account adds to the ones the hook
/// environment already carries. Empty for the machine's own login.
pub(crate) fn account_variables(
    accounts: &AgentAccounts,
    account: Option<Uuid>,
) -> Vec<(&'static str, String)> {
    let Some(account) = account.and_then(|id| accounts.get(id)) else {
        return Vec::new();
    };
    let mut vars = account_directory_variables(account);
    if account.is_api() {
        if let Some(target_env) = account.effective_api_key_env() {
            let secret_value = if account.use_keychain {
                load_account_api_key(account.id, &account.agent).ok()
            } else if !account.source_env.trim().is_empty() {
                std::env::var(account.source_env.trim())
                    .ok()
                    .filter(|v| !v.is_empty())
            } else {
                std::env::var(target_env).ok().filter(|v| !v.is_empty())
            };
            if let Some(value) = secret_value {
                vars.push((target_env, value));
            }
        }
    }
    vars
}

/// Environment variables that must be explicitly unset (`tmux set-environment -u`)
/// for this account. Plan accounts unset their CLI's API key variable so an
/// ambient key in the shell never overrides subscription/plan billing.
pub(crate) fn account_unset_variables(
    accounts: &AgentAccounts,
    account: Option<Uuid>,
) -> Vec<&'static str> {
    let Some(account) = account.and_then(|id| accounts.get(id)) else {
        return Vec::new();
    };
    if !account.is_plan() {
        return Vec::new();
    }
    match account.agent.as_str() {
        "claude" => vec![CLAUDE_API_KEY_ENV],
        "codex" => vec![CODEX_API_KEY_ENV],
        "grok" => vec![GROK_API_KEY_ENV],
        _ => Vec::new(),
    }
}

/// Add a Plan account with default badge/colour (backward-compatible entry point).
#[cfg(test)]
pub(crate) fn register_account(
    accounts: &mut AgentAccounts,
    agent: &str,
    name: &str,
    path: &Path,
) -> std::result::Result<Uuid, String> {
    register_plan_account(
        accounts,
        agent,
        name,
        path,
        AccountBadge::User,
        AccountColor::None,
    )
}

/// Add a Plan account backed by an isolated directory.
pub(crate) fn register_plan_account(
    accounts: &mut AgentAccounts,
    agent: &str,
    name: &str,
    path: &Path,
    badge: AccountBadge,
    color: AccountColor,
) -> std::result::Result<Uuid, String> {
    if !agent_supports_plan_accounts(agent) {
        return Err(tf!(
            "{agent} にはアカウントを指定する方法がありません。",
            agent = agent
        ));
    }
    let name = name.trim();
    if name.is_empty() {
        return Err(tr("アカウントの名前を入力してください。").into());
    }
    if !path.is_dir() {
        return Err(tf!(
            "{path} はフォルダではありません。",
            path = path.display()
        ));
    }
    // Two names for one directory is two rows that cannot be told apart
    // afterwards, and a usage reading that is counted twice.
    if let Some(existing) = accounts
        .accounts
        .iter()
        .find(|account| account.is_plan() && account.path == path)
    {
        return Err(tf!(
            "このフォルダは「{name}」として既に登録されています。",
            name = existing.name.clone()
        ));
    }
    if accounts
        .accounts
        .iter()
        .any(|account| account.agent == agent && account.name == name)
    {
        return Err(tf!("「{name}」という名前は既にあります。", name = name));
    }
    let id = Uuid::new_v4();
    accounts.accounts.push(AgentAccount {
        id,
        agent: agent.to_owned(),
        name: name.to_owned(),
        path: path.to_owned(),
        auth_mode: AccountAuthMode::Plan,
        api_key_env: String::new(),
        source_env: String::new(),
        use_keychain: false,
        badge,
        color,
    });
    Ok(id)
}

/// Add an API account backed by macOS Keychain or an environment variable.
#[allow(clippy::too_many_arguments)]
pub(crate) fn register_api_account(
    accounts: &mut AgentAccounts,
    agent: &str,
    name: &str,
    api_key_env: &str,
    source_env: &str,
    use_keychain: bool,
    badge: AccountBadge,
    color: AccountColor,
) -> std::result::Result<Uuid, String> {
    if default_api_key_env(agent).is_none() {
        return Err(tf!(
            "{agent} にはアカウントを指定する方法がありません。",
            agent = agent
        ));
    }
    let name = name.trim();
    if name.is_empty() {
        return Err(tr("アカウントの名前を入力してください。").into());
    }
    if accounts
        .accounts
        .iter()
        .any(|account| account.agent == agent && account.name == name)
    {
        return Err(tf!("「{name}」という名前は既にあります。", name = name));
    }
    let target_env = api_key_env.trim();
    let resolved_target = if target_env.is_empty() {
        default_api_key_env(agent).unwrap_or_default()
    } else if let Some(known) = known_api_key_env(target_env) {
        known
    } else {
        return Err(tf!(
            "環境変数名「{env}」はサポートされていません。",
            env = target_env
        ));
    };
    let source = source_env.trim();
    if !source.is_empty()
        && !source
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_')
    {
        return Err(tr("環境変数名には英数字とアンダースコアのみ使えます。").into());
    }
    let id = Uuid::new_v4();
    accounts.accounts.push(AgentAccount {
        id,
        agent: agent.to_owned(),
        name: name.to_owned(),
        path: PathBuf::new(),
        auth_mode: AccountAuthMode::Api,
        api_key_env: resolved_target.to_owned(),
        source_env: source.to_owned(),
        use_keychain,
        badge,
        color,
    });
    Ok(id)
}

/// Whether a launch under this account can go ahead, and why not when it
/// cannot.
pub(crate) fn account_ready_to_launch(
    accounts: &AgentAccounts,
    account: Option<Uuid>,
) -> std::result::Result<(), String> {
    let Some(account) = account else {
        return Ok(());
    };
    let Some(account) = accounts.get(account) else {
        return Err(tr("選んだアカウントが見つかりません。").into());
    };
    if account.is_plan() && !account.path.is_dir() {
        return Err(tf!(
            "アカウント「{name}」のフォルダが見つかりません。",
            name = account.name.clone()
        ));
    }
    if account.is_api() {
        if !account.path.as_os_str().is_empty() && !account.path.is_dir() {
            return Err(tf!(
                "アカウント「{name}」のフォルダが見つかりません。",
                name = account.name.clone()
            ));
        }
        if !account.use_keychain && !account.source_env.trim().is_empty() {
            let env_name = account.source_env.trim();
            if std::env::var(env_name)
                .ok()
                .filter(|v| !v.is_empty())
                .is_none()
            {
                return Err(tf!(
                    "アカウント「{name}」の環境変数 {env} が設定されていません。",
                    name = account.name.clone(),
                    env = env_name
                ));
            }
        }
    }
    Ok(())
}

/// Keychain service identifier for an API account.
pub(crate) fn account_keychain_service(id: Uuid) -> String {
    format!("com.buddypia.operon.account.{id}")
}

/// Store an API key in macOS Keychain via `security -i` (stdin, never argv).
#[cfg(all(target_os = "macos", not(test)))]
pub(crate) fn store_account_api_key(id: Uuid, agent: &str, secret: &str) -> Result<()> {
    let secret = secret.trim();
    if secret.is_empty() {
        return Err(anyhow!(tr("API キーを入力してください。")));
    }
    if secret.contains('\n') || secret.contains('\r') {
        return Err(anyhow!(tr("API キーに改行は含められません。")));
    }
    let service = account_keychain_service(id);
    let escaped_secret = secret.replace('\\', "\\\\").replace('"', "\\\"");
    let line = format!(
        "add-generic-password -U -s \"{service}\" -a \"{agent}\" -w \"{escaped_secret}\"\n"
    );
    let mut command = Command::new("security");
    command.arg("-i");
    let status =
        run_command_with_stdin_timeout(&mut command, line.as_bytes(), Duration::from_secs(5))?;
    if !status.success() {
        return Err(anyhow!("keychain write failed (exit {})", status));
    }
    Ok(())
}

#[cfg(any(not(target_os = "macos"), test))]
pub(crate) fn store_account_api_key(_id: Uuid, _agent: &str, secret: &str) -> Result<()> {
    if secret.trim().is_empty() {
        return Err(anyhow!(tr("API キーを入力してください。")));
    }
    Ok(())
}

/// Read an API key from macOS Keychain at launch time.
#[cfg(all(target_os = "macos", not(test)))]
pub(crate) fn load_account_api_key(id: Uuid, agent: &str) -> Result<String> {
    let service = account_keychain_service(id);
    let mut command = Command::new("security");
    command.args(["find-generic-password", "-s", &service, "-a", agent, "-w"]);
    let output = run_command_with_timeout(&mut command, Duration::from_secs(5))?;
    if !output.status.success() {
        return Err(anyhow!("keychain entry not found"));
    }
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned())
}

#[cfg(any(not(target_os = "macos"), test))]
pub(crate) fn load_account_api_key(_id: Uuid, _agent: &str) -> Result<String> {
    Err(anyhow!("keychain disabled in test build"))
}

/// Remove an API key from macOS Keychain when its account is forgotten.
#[cfg(all(target_os = "macos", not(test)))]
pub(crate) fn delete_account_api_key(id: Uuid, agent: &str) {
    let service = account_keychain_service(id);
    let mut command = Command::new("security");
    command.args(["delete-generic-password", "-s", &service, "-a", agent]);
    let _ = run_command_with_timeout(&mut command, Duration::from_secs(5));
}

#[cfg(any(not(target_os = "macos"), test))]
pub(crate) fn delete_account_api_key(_id: Uuid, _agent: &str) {}

/// Shell command line to open an isolated Plan login in Terminal.app.
pub(crate) fn account_login_shell_command(account: &AgentAccount) -> Option<String> {
    if !account.is_plan() {
        return None;
    }
    let login_cmd = agent_login_command(&account.agent)?;
    let mut parts = Vec::new();
    for (key, value) in account_directory_variables(account) {
        parts.push(format!("{key}={}", shell_quote(&value)));
    }
    for unset_key in match account.agent.as_str() {
        "claude" => vec![CLAUDE_API_KEY_ENV],
        "codex" => vec![CODEX_API_KEY_ENV],
        "grok" => vec![GROK_API_KEY_ENV],
        _ => Vec::new(),
    } {
        parts.push(format!("{unset_key}="));
    }
    parts.push(login_cmd.to_owned());
    Some(parts.join(" "))
}

pub(crate) fn agent_accounts_path(data_file: &Path) -> PathBuf {
    data_file
        .parent()
        .unwrap_or(Path::new("."))
        .join(AGENT_ACCOUNTS_FILE_NAME)
}

/// A file that cannot be read or cannot be parsed means no accounts, which is
/// the launch every build before this one made.
#[cfg(test)]
pub(crate) fn load_agent_accounts(data_file: &Path) -> AgentAccounts {
    load_agent_accounts_reporting(data_file).0
}

/// `load_agent_accounts`, and where a file it could not use was moved.
pub(crate) fn load_agent_accounts_reporting(data_file: &Path) -> (AgentAccounts, Option<PathBuf>) {
    let (accounts, aside) = read_sidecar_or_set_aside(
        &agent_accounts_path(data_file),
        AGENT_ACCOUNTS_FILE_MAX_BYTES,
    );
    (accounts.unwrap_or_default(), aside)
}

pub(crate) fn save_agent_accounts(data_file: &Path, accounts: &AgentAccounts) -> Result<()> {
    let encoded = serde_json::to_string_pretty(accounts)?;
    write_file_atomically(
        &agent_accounts_path(data_file),
        format!("{encoded}\n").as_bytes(),
    )?
    .accept_best_effort_dir_sync();
    Ok(())
}
