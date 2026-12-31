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

    pub(crate) fn wire_name(self) -> &'static str {
        match self {
            Self::User => "user",
            Self::Work => "work",
            Self::Personal => "personal",
            Self::Api => "api",
            Self::Team => "team",
            Self::Star => "star",
            Self::Shield => "shield",
        }
    }

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::User => tr("標準"),
            Self::Work => tr("仕事"),
            Self::Personal => tr("個人"),
            Self::Api => tr("API"),
            Self::Team => tr("チーム"),
            Self::Star => tr("スター"),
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

    pub(crate) fn badge_wire_name(&self) -> &'static str {
        if self.badge == AccountBadge::User && self.is_api() {
            "api"
        } else {
            self.badge.wire_name()
        }
    }

    /// The colour the account is drawn in: its own, or, where none was chosen,
    /// amber for an API account and the quiet ink for a plan's.
    pub(crate) fn ink(&self, palette: &Palette) -> Color32 {
        if self.color == AccountColor::None && self.is_api() {
            return AccountColor::Amber.resolve(palette);
        }
        self.color.resolve(palette)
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
    create_private_directory(&dir)?;
    if agent == "opencode" {
        create_private_directory(&dir.join("config"))?;
        create_private_directory(&dir.join("data"))?;
        create_private_directory(&dir.join("state"))?;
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
            .unwrap_or_else(|| tr("この Mac").to_owned());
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

/// Resolve the `KEY=VALUE` pairs a launch under this account adds, failing
/// closed with a user-facing reason when an API account's key cannot be loaded.
pub(crate) fn resolve_account_variables_with(
    accounts: &AgentAccounts,
    account: Option<Uuid>,
    key_loader: &dyn Fn(Uuid, &str) -> Result<String>,
    env_loader: &dyn Fn(&str) -> Option<String>,
) -> std::result::Result<Vec<(&'static str, String)>, String> {
    let Some(account_id) = account else {
        return Ok(Vec::new());
    };
    let Some(account) = accounts.get(account_id) else {
        return Err(tr("選んだアカウントが見つかりません。").into());
    };
    let mut vars = account_directory_variables(account);
    if account.is_api() {
        let Some(target_env) = account.effective_api_key_env() else {
            return Err(tf!(
                "アカウント「{name}」の API キー環境変数が不正です。",
                name = account.name.clone()
            ));
        };
        let secret_value = if account.use_keychain {
            match key_loader(account.id, &account.agent) {
                Ok(v) if !v.trim().is_empty() => v,
                Ok(_) => {
                    return Err(tf!(
                        "アカウント「{name}」の API キーが Keychain に空で保存されています。",
                        name = account.name.clone()
                    ));
                }
                Err(_) => {
                    return Err(tf!(
                        "アカウント「{name}」の API キーを Keychain から読み込めませんでした。",
                        name = account.name.clone()
                    ));
                }
            }
        } else {
            let env_name = if !account.source_env.trim().is_empty() {
                account.source_env.trim()
            } else {
                target_env
            };
            match env_loader(env_name).filter(|v| !v.is_empty()) {
                Some(v) => v,
                None => {
                    return Err(tf!(
                        "アカウント「{name}」の環境変数 {env} が設定されていません。",
                        name = account.name.clone(),
                        env = env_name
                    ));
                }
            }
        };
        if secret_value.contains('\n') || secret_value.contains('\r') || secret_value.contains('\0')
        {
            return Err(tf!(
                "アカウント「{name}」の API キーに制御文字を含められません。",
                name = account.name.clone()
            ));
        }
        vars.push((target_env, secret_value));
    }
    Ok(vars)
}

pub(crate) fn resolve_account_variables(
    accounts: &AgentAccounts,
    account: Option<Uuid>,
) -> std::result::Result<Vec<(&'static str, String)>, String> {
    resolve_account_variables_with(accounts, account, &load_account_api_key, &|name| {
        std::env::var(name).ok()
    })
}

/// The `KEY=VALUE` pairs a launch under this account adds to the ones the hook
/// environment already carries. Empty for the machine's own login.
#[cfg(test)]
pub(crate) fn account_variables(
    accounts: &AgentAccounts,
    account: Option<Uuid>,
) -> Vec<(&'static str, String)> {
    resolve_account_variables(accounts, account).unwrap_or_else(|_| {
        account
            .and_then(|id| accounts.get(id))
            .map(account_directory_variables)
            .unwrap_or_default()
    })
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
        return Err(anyhow!(tf!("security コマンドの失敗（{p0}）", p0 = status)));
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

impl OperonApp {
    /// Register a login: a name the person chose and a folder they pick.
    pub(crate) fn choose_agent_account_folder(&mut self) {
        let selection = rfd::FileDialog::new()
            .set_title(tr("アカウントのフォルダを選択"))
            .pick_folder();
        self.add_agent_account(selection);
    }

    /// The choice, separated from the dialog that made it, so that every
    /// refusal is testable without a window.
    pub(crate) fn add_agent_account(&mut self, selection: Option<PathBuf>) {
        // A cancelled picker changes nothing and says nothing.
        let Some(path) = selection else {
            return;
        };
        let agent = self.account_agent_input.clone();
        let name = self.account_name_input.clone();
        let badge = self.account_badge_input;
        let color = self.account_color_input;
        match register_plan_account(&mut self.accounts, &agent, &name, &path, badge, color) {
            Ok(_) => {
                if let Err(error) = save_agent_accounts(&self.data_file, &self.accounts) {
                    self.notice_failed(tf!(
                        "アカウントの記録を保存できませんでした: {error}",
                        error = error
                    ));
                    return;
                }
                self.account_name_input.clear();
                self.notice_briefly(tf!("アカウント「{name}」を追加しました。", name = name));
                self.request_hook_apply(self.hooks_enabled);
            }
            Err(reason) => self.notice = Some(reason),
        }
    }

    /// Creates a managed Plan profile directory under Operon's data folder,
    /// registers the account, installs hooks, and opens Terminal.app to run the
    /// CLI's interactive login command.
    pub(crate) fn create_and_login_plan_account(&mut self) {
        let agent = self.account_agent_input.clone();
        let name = self.account_name_input.trim().to_owned();
        if !agent_supports_plan_accounts(&agent) {
            self.notice = Some(tf!(
                "{agent} はフォルダ分離ログインに対応していません。API アカウントを使用してください。",
                agent = agent_short_label(&agent)
            ));
            return;
        }
        if name.is_empty() {
            self.notice = Some(tr("アカウントの名前を入力してください。").into());
            return;
        }
        let provisional_id = Uuid::new_v4();
        let dir = match prepare_managed_plan_dir(&self.data_file, &agent, provisional_id) {
            Ok(dir) => dir,
            Err(error) => {
                self.notice_failed(tf!(
                    "アカウント用フォルダを作成できませんでした: {error}",
                    error = error
                ));
                return;
            }
        };
        let badge = self.account_badge_input;
        let color = self.account_color_input;
        match register_plan_account(&mut self.accounts, &agent, &name, &dir, badge, color) {
            Ok(id) => {
                if let Err(error) = save_agent_accounts(&self.data_file, &self.accounts) {
                    self.notice_failed(tf!(
                        "アカウントの記録を保存できませんでした: {error}",
                        error = error
                    ));
                    return;
                }
                self.account_name_input.clear();
                self.request_hook_apply(self.hooks_enabled);
                if let Some(account) = self.accounts.get(id).cloned() {
                    match open_account_login_in_terminal(&account) {
                        Ok(()) => {
                            self.notice_briefly(tf!(
                                "アカウント「{name}」を作成し、Terminal.app でログイン画面を開きました。",
                                name = name
                            ));
                        }
                        Err(error) => {
                            self.notice_failed(tf!(
                                "アカウント「{name}」を作成しましたが、ログイン画面を開けませんでした: {error}",
                                name = name,
                                error = error.root_cause()
                            ));
                        }
                    }
                }
            }
            Err(reason) => {
                let _ = fs::remove_dir_all(&dir);
                self.notice = Some(reason);
            }
        }
    }

    /// Re-opens the interactive Plan login terminal for an already registered account.
    pub(crate) fn open_plan_account_login(&mut self, id: Uuid) {
        let Some(account) = self.accounts.get(id).cloned() else {
            return;
        };
        match open_account_login_in_terminal(&account) {
            Ok(()) => {
                self.notice_briefly(tf!(
                    "アカウント「{name}」のログイン画面を Terminal.app で開きました。",
                    name = account.name
                ));
            }
            Err(error) => {
                self.notice_failed(tf!(
                    "ログイン画面を開けませんでした: {error}",
                    error = error.root_cause()
                ));
            }
        }
    }

    /// Registers an API account (backed by macOS Keychain or an environment variable).
    pub(crate) fn add_api_agent_account(&mut self) {
        let agent = self.account_agent_input.clone();
        let name = self.account_name_input.trim().to_owned();
        let target_env = self.account_api_env_input.trim().to_owned();
        let source_env = self.account_source_env_input.trim().to_owned();
        let use_keychain = self.account_use_keychain_input;
        let badge = if self.account_badge_input == AccountBadge::User {
            AccountBadge::Api
        } else {
            self.account_badge_input
        };
        let color = self.account_color_input;
        if use_keychain && self.account_api_secret_input.trim().is_empty() {
            self.notice = Some(tr("API キーを入力してください。").into());
            return;
        }
        match register_api_account(
            &mut self.accounts,
            &agent,
            &name,
            &target_env,
            &source_env,
            use_keychain,
            badge,
            color,
        ) {
            Ok(id) => {
                if use_keychain {
                    let secret = std::mem::take(&mut self.account_api_secret_input);
                    if let Err(error) = store_account_api_key(id, &agent, &secret) {
                        self.accounts.accounts.retain(|a| a.id != id);
                        self.notice_failed(tf!(
                            "Keychain に API キーを保存できませんでした: {error}",
                            error = error
                        ));
                        return;
                    }
                } else {
                    self.account_api_secret_input.clear();
                }
                if let Err(error) = save_agent_accounts(&self.data_file, &self.accounts) {
                    self.notice_failed(tf!(
                        "アカウントの記録を保存できませんでした: {error}",
                        error = error
                    ));
                    return;
                }
                self.account_name_input.clear();
                self.account_source_env_input.clear();
                self.notice_briefly(tf!("API アカウント「{name}」を追加しました。", name = name));
            }
            Err(reason) => self.notice = Some(reason),
        }
    }

    /// Resolve the effective project or group account binding for `(project_id, agent)`.
    pub(crate) fn resolve_project_account_binding(
        &self,
        project_id: Uuid,
        agent: &str,
    ) -> Option<&AccountBinding> {
        let group_id = self.project_group(project_id).map(|g| g.id);
        self.accounts.resolve_binding(project_id, group_id, agent)
    }

    /// Apply any project/group account binding to the Launch Sheet's current selection.
    pub(crate) fn apply_project_account_binding_to_launch(&mut self) {
        let Some(project_id) = self.selected_project else {
            return;
        };
        if let Some(binding) =
            self.resolve_project_account_binding(project_id, &self.selected_agent)
        {
            self.agent_account_input = binding.account;
        } else if let Some(current) = self.agent_account_input {
            if self
                .accounts
                .get(current)
                .is_none_or(|acc| acc.agent != self.selected_agent)
            {
                self.agent_account_input = None;
            }
        }
    }

    /// Save a project or project-group account binding.
    pub(crate) fn set_account_binding(
        &mut self,
        scope: AccountBindingScope,
        agent: &str,
        account: Option<Uuid>,
        locked: bool,
    ) {
        self.accounts.set_binding(scope, agent, account, locked);
        if let Err(error) = save_agent_accounts(&self.data_file, &self.accounts) {
            self.notice_failed(tf!(
                "アカウントの記録を保存できませんでした: {error}",
                error = error
            ));
            return;
        }
        self.apply_project_account_binding_to_launch();
    }

    /// Remove a project or project-group account binding.
    pub(crate) fn clear_account_binding(&mut self, scope: AccountBindingScope, agent: &str) {
        self.accounts.clear_binding(scope, agent);
        if let Err(error) = save_agent_accounts(&self.data_file, &self.accounts) {
            self.notice_failed(tf!(
                "アカウントの記録を保存できませんでした: {error}",
                error = error
            ));
        }
    }

    /// Remove a login. The folder is left as it is; Keychain API secrets are removed.
    pub(crate) fn forget_agent_account(&mut self, id: Uuid) {
        if let Some(removed) = self.accounts.get(id).cloned() {
            if removed.is_api() && removed.use_keychain {
                delete_account_api_key(removed.id, &removed.agent);
            }
        }
        self.accounts.accounts.retain(|account| account.id != id);
        self.accounts.sessions.retain(|record| record.account != id);
        self.accounts
            .bindings
            .retain(|binding| binding.account != Some(id));
        if self.agent_account_input == Some(id) {
            self.agent_account_input = None;
        }
        if let Err(error) = save_agent_accounts(&self.data_file, &self.accounts) {
            self.notice_failed(tf!(
                "アカウントの記録を保存できませんでした: {error}",
                error = error
            ));
        }
    }

    pub(crate) fn ui_launch_account_row(
        &mut self,
        ui: &mut egui::Ui,
        palette: &Palette,
        project_id: Uuid,
    ) {
        if agent_supports_accounts(&self.selected_agent) {
            let binding = self
                .resolve_project_account_binding(project_id, &self.selected_agent)
                .cloned();
            let locked = binding.as_ref().is_some_and(|b| b.locked);
            if locked {
                if let Some(bound) = binding.as_ref() {
                    self.agent_account_input = bound.account;
                }
            }
            let registered = self
                .accounts
                .for_agent(&self.selected_agent)
                .into_iter()
                .cloned()
                .collect::<Vec<_>>();
            let first_plan = registered.iter().find(|a| a.is_plan()).map(|a| a.id);
            let first_api = registered.iter().find(|a| a.is_api()).map(|a| a.id);
            let current_account = self
                .agent_account_input
                .and_then(|id| self.accounts.get(id))
                .cloned();
            launch_field(ui, tr("アカウント"), |ui| {
                if locked {
                    ui.label(
                        RichText::new(ICON_LOCK)
                            .size(12.5)
                            .color(palette.text_muted),
                    )
                    .on_hover_text(tr(
                        "このプロジェクト/グループはアカウントが固定されています",
                    ));
                    if let Some(acc) = current_account.as_ref() {
                        account_chip(ui, palette, acc, AccountChip::NameAndMode);
                    } else {
                        ui.label(RichText::new(tr("この Mac")).strong());
                    }
                    ui.label(
                        RichText::new(tr("プロジェクト設定で固定"))
                            .small()
                            .color(palette.text_faint),
                    );
                } else {
                    let chosen = current_account
                        .as_ref()
                        .map(AgentAccount::menu_label)
                        .unwrap_or_else(|| tr("この Mac").to_owned());
                    choice_box("launch-account")
                        .selected_text(chosen)
                        .width(LAUNCH_FIELD_WIDTH)
                        .show_ui(ui, |ui| {
                            ui.selectable_value(
                                &mut self.agent_account_input,
                                None,
                                tr("この Mac"),
                            );
                            for account in &registered {
                                ui.selectable_value(
                                    &mut self.agent_account_input,
                                    Some(account.id),
                                    account.menu_label(),
                                );
                            }
                        });
                    if let Some(acc) = current_account.as_ref() {
                        account_chip(ui, palette, acc, AccountChip::Name);
                    }
                    // Quick Plan / API mode switcher when the user has registered
                    // Plan and/or API profiles for this CLI.
                    if first_plan.is_some() && first_api.is_some() {
                        let is_api_selected =
                            current_account.as_ref().is_some_and(AgentAccount::is_api);
                        if ui
                            .selectable_label(!is_api_selected, tr("プラン"))
                            .clicked()
                            && is_api_selected
                        {
                            self.agent_account_input = first_plan;
                        }
                        if ui.selectable_label(is_api_selected, "API").clicked() && !is_api_selected
                        {
                            self.agent_account_input = first_api;
                        }
                    } else if registered.is_empty() {
                        ui.end_row();
                        ui.label(RichText::new(tr("「設定」で追加できます。")).small().weak());
                    }
                }
            });
        }
    }

    /// Under the row whose delete button was pressed: what goes with the
    /// account, and the two answers.
    fn ui_account_delete_question(
        &mut self,
        ui: &mut egui::Ui,
        palette: &Palette,
        account: &AgentAccount,
    ) {
        let detail = if account.is_api() && account.use_keychain {
            tr("Keychain に保存した API キーも削除され、プロジェクトの固定も外れます。")
        } else if account.is_plan() {
            tr("フォルダは残り、プロジェクトの固定は外れます。")
        } else {
            tr("プロジェクトの固定は外れます。")
        };
        let answer = delete_question(
            ui,
            palette,
            tr("このアカウントを削除しますか？"),
            detail,
            tr("削除"),
        );
        if answer.is_some() {
            self.account_delete_armed = None;
        }
        if answer == Some(true) {
            self.forget_agent_account(account.id);
        }
    }

    /// Registering a login. It sits under the hook setting because that is what
    /// it changes the reach of: every account added here gets the managed hooks
    /// too, which is what keeps the state chip moving for a session that is not
    /// running as the machine's own login.
    pub(crate) fn ui_agent_accounts(&mut self, ui: &mut egui::Ui, palette: &Palette) {
        wide_card(ui, palette, |ui| self.ui_registered_accounts(ui, palette));
        if !self.accounts.accounts.is_empty()
            && (!self.session_arrangement.groups.is_empty() || !self.store.projects.is_empty())
        {
            ui.add_space(SPACE_MD);
            wide_card(ui, palette, |ui| self.ui_account_bindings(ui, palette));
        }
    }

    fn ui_registered_accounts(&mut self, ui: &mut egui::Ui, palette: &Palette) {
        section_title(ui, palette, tr("エージェントのアカウント"));
        ui.label(
            RichText::new(tr(
                "CLI ごとに会社用・個人用のプランログインや API キーを分けて管理できます。プランアカウントはフォルダ分離で実行し、API キーは macOS Keychain または環境変数から注入します。",
            ))
            .small()
            .color(palette.text_muted),
        );
        ui.add_space(SPACE_XS);
        let registered = self.accounts.accounts.clone();
        for account in &registered {
            let (delete, login) = title_row(
                ui,
                |ui| {
                    let delete =
                        small_icon_button(ui, palette, ICON_DELETE, tr("このアカウントを削除"))
                            .clicked();
                    let login = account.is_plan()
                        && small_icon_button(
                            ui,
                            palette,
                            ICON_LOGIN,
                            tr("Terminal.app でログイン"),
                        )
                        .clicked();
                    (delete, login)
                },
                |ui| {
                    ui.label(
                        RichText::new(agent_choice_copy(&account.agent).0)
                            .size(12.0)
                            .color(palette.text_muted),
                    );
                    account_chip(ui, palette, account, AccountChip::NameAndMode);
                    let detail = if account.is_plan() {
                        account.path.display().to_string()
                    } else {
                        let target = account.effective_api_key_env().unwrap_or("API_KEY");
                        if account.use_keychain {
                            format!("{target} · Keychain")
                        } else if !account.source_env.trim().is_empty() {
                            format!("{target} ← ${}", account.source_env.trim())
                        } else {
                            format!("{target} (env)")
                        }
                    };
                    ui.add(
                        egui::Label::new(RichText::new(detail).small().color(palette.text_muted))
                            .truncate(),
                    );
                },
            );
            if delete {
                self.account_delete_armed = Some(account.id);
            }
            if login {
                self.open_plan_account_login(account.id);
            }
            if self.account_delete_armed == Some(account.id) {
                self.ui_account_delete_question(ui, palette, account);
            }
        }
        if registered.is_empty() {
            ui.label(
                RichText::new(tr("まだ登録されていません。"))
                    .small()
                    .color(palette.text_muted),
            );
        }
        ui.add_space(SPACE_XS);
        // Add-account form
        ui.horizontal_wrapped(|ui| {
            let previous_agent = self.account_agent_input.clone();
            choice_box("account-agent")
                .selected_text(agent_choice_copy(&self.account_agent_input).0)
                .width(150.0)
                .show_ui(ui, |ui| {
                    for agent in AGENTS.iter().filter(|agent| agent_supports_accounts(agent)) {
                        ui.selectable_value(
                            &mut self.account_agent_input,
                            (*agent).to_owned(),
                            agent_choice_copy(agent).0,
                        );
                    }
                });
            if self.account_agent_input != previous_agent {
                if !agent_supports_plan_accounts(&self.account_agent_input) {
                    self.account_auth_mode_input = AccountAuthMode::Api;
                }
                self.account_api_env_input = default_api_key_env(&self.account_agent_input)
                    .unwrap_or_default()
                    .to_owned();
            }
            let plan_supported = agent_supports_plan_accounts(&self.account_agent_input);
            if !plan_supported {
                self.account_auth_mode_input = AccountAuthMode::Api;
            }
            ui.add_enabled(
                plan_supported,
                egui::Button::selectable(
                    self.account_auth_mode_input == AccountAuthMode::Plan,
                    tr("プラン"),
                ),
            )
            .clicked()
            .then(|| self.account_auth_mode_input = AccountAuthMode::Plan);
            if ui
                .selectable_label(self.account_auth_mode_input == AccountAuthMode::Api, "API")
                .clicked()
            {
                self.account_auth_mode_input = AccountAuthMode::Api;
                if self.account_api_env_input.is_empty() {
                    self.account_api_env_input = default_api_key_env(&self.account_agent_input)
                        .unwrap_or_default()
                        .to_owned();
                }
            }
            ui.add(
                egui::TextEdit::singleline(&mut self.account_name_input)
                    .hint_text(tr("例: 仕事"))
                    .desired_width(130.0),
            );
            choice_box("account-badge")
                .selected_text(format!(
                    "{} {}",
                    self.account_badge_input.icon(),
                    self.account_badge_input.label()
                ))
                .width(96.0)
                .show_ui(ui, |ui| {
                    for badge in AccountBadge::ALL {
                        ui.selectable_value(
                            &mut self.account_badge_input,
                            badge,
                            format!("{} {}", badge.icon(), badge.label()),
                        );
                    }
                });
            choice_box("account-color")
                .selected_text(
                    RichText::new(self.account_color_input.label())
                        .color(self.account_color_input.resolve(palette)),
                )
                .width(88.0)
                .show_ui(ui, |ui| {
                    for color in AccountColor::ALL {
                        ui.selectable_value(
                            &mut self.account_color_input,
                            color,
                            RichText::new(color.label()).color(color.resolve(palette)),
                        );
                    }
                });
        });
        match self.account_auth_mode_input {
            AccountAuthMode::Plan => {
                ui.horizontal_wrapped(|ui| {
                    if icon_text_button(ui, ICON_LOGIN, tr("新規作成してログイン")).clicked()
                    {
                        self.create_and_login_plan_account();
                    }
                    if icon_text_button(ui, ICON_ADD, tr("フォルダを選んで追加")).clicked()
                    {
                        self.choose_agent_account_folder();
                    }
                });
            }
            AccountAuthMode::Api => {
                ui.horizontal_wrapped(|ui| {
                    let current_env = if self.account_api_env_input.is_empty() {
                        default_api_key_env(&self.account_agent_input)
                            .unwrap_or(CLAUDE_API_KEY_ENV)
                            .to_owned()
                    } else {
                        self.account_api_env_input.clone()
                    };
                    choice_box("account-api-env")
                        .selected_text(&current_env)
                        .width(175.0)
                        .show_ui(ui, |ui| {
                            for env_name in SUPPORTED_API_KEY_ENVS {
                                ui.selectable_value(
                                    &mut self.account_api_env_input,
                                    (*env_name).to_owned(),
                                    *env_name,
                                );
                            }
                        });
                    choice_mark(ui, palette, |ui| {
                        ui.checkbox(&mut self.account_use_keychain_input, tr("Keychain に保存"))
                    });
                    if self.account_use_keychain_input {
                        ui.add(
                            egui::TextEdit::singleline(&mut self.account_api_secret_input)
                                .password(true)
                                .hint_text(tr("API キーを入力"))
                                .desired_width(180.0),
                        );
                    } else {
                        ui.add(
                            egui::TextEdit::singleline(&mut self.account_source_env_input)
                                .hint_text(tr("参照する環境変数名（任意）"))
                                .desired_width(190.0),
                        );
                    }
                    if icon_text_button(ui, ICON_ADD, tr("API アカウントを追加")).clicked()
                    {
                        self.add_api_agent_account();
                    }
                });
            }
        }
    }

    /// Which account a project or a group starts its sessions with.
    fn ui_account_bindings(&mut self, ui: &mut egui::Ui, palette: &Palette) {
        section_title(ui, palette, tr("プロジェクト・グループ別のアカウント固定"));
        ui.label(
                RichText::new(tr(
                    "会社用・個人用のグループやプロジェクトごとに使うアカウントを割り当てられます。「固定」をオンにすると他のアカウントでの誤起動を防ぎます。",
                ))
                .small()
                .color(palette.text_muted),
            );
        ui.add_space(SPACE_XS);
        let groups = self
            .session_arrangement
            .groups
            .iter()
            .map(|g| {
                (
                    AccountBindingScope::Group(g.id),
                    format!("[{}] {}", tr("グループ"), g.name),
                )
            })
            .collect::<Vec<_>>();
        let projects = self
            .store
            .projects
            .iter()
            .map(|p| (AccountBindingScope::Project(p.id), p.name.clone()))
            .collect::<Vec<_>>();
        let scopes = groups.into_iter().chain(projects).collect::<Vec<_>>();
        let agents_with_accounts = AGENTS
            .iter()
            .copied()
            .filter(|agent| !self.accounts.for_agent(agent).is_empty())
            .collect::<Vec<_>>();
        for (scope, scope_label) in scopes {
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(&scope_label).strong());
                for agent in &agents_with_accounts {
                    let current = self.accounts.binding_for(scope, agent).cloned();
                    let selected_account = current.as_ref().and_then(|b| b.account);
                    let is_bound = current.is_some();
                    let mut locked = current.as_ref().is_some_and(|b| b.locked);
                    let candidates = self
                        .accounts
                        .for_agent(agent)
                        .into_iter()
                        .cloned()
                        .collect::<Vec<_>>();
                    let selected_text = if !is_bound {
                        format!("{}: {}", agent_short_label(agent), tr("未設定"))
                    } else if let Some(acc) = selected_account.and_then(|id| self.accounts.get(id))
                    {
                        format!("{}: {}", agent_short_label(agent), acc.menu_label())
                    } else {
                        format!("{}: {}", agent_short_label(agent), tr("この Mac"))
                    };
                    let mut next_choice: Option<Option<Option<Uuid>>> = None;
                    choice_box(("acct-bind", scope, *agent))
                        .selected_text(selected_text)
                        .width(175.0)
                        .show_ui(ui, |ui| {
                            if ui.selectable_label(!is_bound, tr("未設定")).clicked() {
                                next_choice = Some(None);
                            }
                            if ui
                                .selectable_label(
                                    is_bound && selected_account.is_none(),
                                    tr("この Mac"),
                                )
                                .clicked()
                            {
                                next_choice = Some(Some(None));
                            }
                            for acc in &candidates {
                                if ui
                                    .selectable_label(
                                        selected_account == Some(acc.id),
                                        acc.menu_label(),
                                    )
                                    .clicked()
                                {
                                    next_choice = Some(Some(Some(acc.id)));
                                }
                            }
                        });
                    if let Some(choice) = next_choice {
                        match choice {
                            None => self.clear_account_binding(scope, agent),
                            Some(acc_id) => {
                                self.set_account_binding(scope, agent, acc_id, locked);
                            }
                        }
                    }
                    if is_bound
                        && choice_mark(ui, palette, |ui| ui.checkbox(&mut locked, tr("固定")))
                            .changed()
                    {
                        self.set_account_binding(scope, agent, selected_account, locked);
                    }
                }
            });
        }
    }
}
