//! Dynamic per-agent model catalog.
//!
//! Avoids a second list of versioned model IDs by discovering available models
//! from each CLI's own source:
//! - Codex: reads `$CODEX_HOME/models_cache.json` (or `~/.codex/models_cache.json`)
//! - Antigravity (`gemini` / `agy`): runs `agy models`
//! - Grok Build (`grok`): runs `grok models`
//! - Claude Code (`claude`): has no command that lists models, so its rows are
//!   the aliases (`fable`, `opus`, `sonnet`, `haiku`) that always start the
//!   newest release, each named after the newest version the pricing table in
//!   `src/meter.rs` knows, then the versions before it (change 373)
//!
//! Discovered lists are merged with per-agent recently used models (MRU) and
//! free-text input remains available as a fallback.

use crate::*;
use std::sync::mpsc::{self, Receiver, TryRecvError};

const CODEX_MODELS_CACHE_FILE: &str = "models_cache.json";
const CODEX_MODELS_CACHE_MAX_BYTES: u64 = 4 * 1024 * 1024;
const MODEL_DISCOVERY_TIMEOUT: Duration = Duration::from_secs(10);
const MODEL_DISCOVERY_STDOUT_LIMIT: usize = 256 * 1024;
const MODEL_DISCOVERY_STDERR_LIMIT: usize = 64 * 1024;

/// The section of a CLI's aliases, which follow its newest releases.
pub(crate) const MODEL_GROUP_LATEST: &str = "latest";
/// The section of versions named exactly, which stay where they are.
pub(crate) const MODEL_GROUP_EARLIER: &str = "earlier";
/// The section of model IDs a person typed that no CLI listed.
pub(crate) const MODEL_GROUP_TYPED: &str = "typed";

fn is_false(value: &bool) -> bool {
    !*value
}

/// One selectable model for an agent CLI.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct AgentModelOption {
    /// Exact `--model` argument value passed to the CLI.
    pub(crate) id: String,
    /// Human-readable label shown in desktop and remote pickers.
    pub(crate) label: String,
    /// What the CLI says the model is for, in the CLI's own words.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub(crate) detail: String,
    /// The section it is listed under: one of the `MODEL_GROUP_*` keys, a
    /// vendor's name, or empty. `model_group_title` gives the heading.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub(crate) group: String,
    /// The model the CLI itself starts when none is named.
    #[serde(default, skip_serializing_if = "is_false")]
    pub(crate) cli_default: bool,
}

impl AgentModelOption {
    pub(crate) fn new(id: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            detail: String::new(),
            group: String::new(),
            cli_default: false,
        }
    }

    pub(crate) fn detail(mut self, detail: impl Into<String>) -> Self {
        self.detail = detail.into();
        self
    }

    pub(crate) fn group(mut self, group: impl Into<String>) -> Self {
        self.group = group.into();
        self
    }

    pub(crate) fn cli_default(mut self, cli_default: bool) -> Self {
        self.cli_default = cli_default;
        self
    }
}

/// Claude Code's model aliases, most capable first. Each starts the newest
/// release of its family, whatever that is on the day.
pub(crate) const CLAUDE_MODEL_ALIASES: [&str; 4] = ["fable", "opus", "sonnet", "haiku"];
/// How many versions before the newest are offered per family.
const CLAUDE_EARLIER_VERSIONS_PER_FAMILY: usize = 2;

/// The versions of one Claude family the pricing table names, newest first:
/// `(major, minor, model id)`, with `claude-opus-5` read as 5.0.
fn claude_family_versions(family: &str) -> Vec<(u32, u32, &'static str)> {
    let prefix = format!("claude-{family}-");
    let mut versions: Vec<(u32, u32, &'static str)> = priced_model_keys()
        .filter_map(|key| {
            let mut parts = key.strip_prefix(prefix.as_str())?.split('-');
            let major = parts.next()?.parse().ok()?;
            let minor = match parts.next() {
                Some(part) => part.parse().ok()?,
                None => 0,
            };
            parts.next().is_none().then_some((major, minor, key))
        })
        .collect();
    versions.sort_by(|a, b| b.cmp(a));
    versions
}

/// `Claude Opus 5.5`, or `Claude Opus 5` for an ID with no minor part.
fn claude_version_label(family: &str, major: u32, minor: u32, id: &str) -> String {
    let mut name = family.to_owned();
    if let Some(first) = name.get_mut(..1) {
        first.make_ascii_uppercase();
    }
    if id.ends_with(&format!("{family}-{major}")) {
        format!("Claude {name} {major}")
    } else {
        format!("Claude {name} {major}.{minor}")
    }
}

/// What Claude Code can be started with: each alias under the name of the
/// version it starts today, then the versions before those by their own IDs.
pub(crate) fn claude_model_options() -> Vec<AgentModelOption> {
    let mut latest = Vec::new();
    let mut earlier = Vec::new();
    for family in CLAUDE_MODEL_ALIASES {
        let versions = claude_family_versions(family);
        let label = versions.first().map_or_else(
            || family.to_owned(),
            |(major, minor, id)| claude_version_label(family, *major, *minor, id),
        );
        latest.push(AgentModelOption::new(family, label).group(MODEL_GROUP_LATEST));
        for (major, minor, id) in versions
            .iter()
            .skip(1)
            .take(CLAUDE_EARLIER_VERSIONS_PER_FAMILY)
        {
            earlier.push(
                AgentModelOption::new(*id, claude_version_label(family, *major, *minor, id))
                    .group(MODEL_GROUP_EARLIER),
            );
        }
    }
    latest.extend(earlier);
    latest
}

/// Whose model `id` is, for the heading it is listed under in a CLI that
/// offers several vendors' models. Empty when the name does not say.
pub(crate) fn model_vendor(id: &str) -> &'static str {
    const VENDORS: [(&str, &str); 5] = [
        ("claude", "Anthropic"),
        ("gpt", "OpenAI"),
        ("codex", "OpenAI"),
        ("gemini", "Google"),
        ("grok", "xAI"),
    ];
    let id = id.to_ascii_lowercase();
    VENDORS
        .iter()
        .find(|(prefix, _)| id.starts_with(prefix))
        .map_or("", |(_, vendor)| vendor)
}

/// The heading of a section of models.
pub(crate) fn model_group_title(group: &str) -> &str {
    match group {
        MODEL_GROUP_LATEST => tr("最新"),
        MODEL_GROUP_EARLIER => tr("以前のバージョン"),
        MODEL_GROUP_TYPED => tr("入力したモデル"),
        "" => tr("その他"),
        vendor => vendor,
    }
}

#[derive(Deserialize)]
struct CodexModelsCache {
    #[serde(default)]
    models: Vec<CodexCacheModelEntry>,
}

#[derive(Deserialize)]
struct CodexCacheModelEntry {
    #[serde(default)]
    slug: String,
    #[serde(default)]
    display_name: Option<String>,
    #[serde(default)]
    description: Option<String>,
    #[serde(default)]
    visibility: Option<String>,
    #[serde(default)]
    priority: Option<i64>,
}

/// Parse `~/.codex/models_cache.json`, keeping visible models sorted by priority.
pub(crate) fn parse_codex_models_cache(json: &str) -> Vec<AgentModelOption> {
    let Ok(cache) = serde_json::from_str::<CodexModelsCache>(json) else {
        return Vec::new();
    };
    let mut ranked: Vec<(i64, usize, AgentModelOption)> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    for (index, entry) in cache.models.into_iter().enumerate() {
        if entry.visibility.as_deref() == Some("hide") {
            continue;
        }
        let id = entry.slug.trim();
        if id.is_empty() || !is_safe_agent_option(id) || !seen.insert(id.to_owned()) {
            continue;
        }
        let label = entry
            .display_name
            .as_deref()
            .map(str::trim)
            .filter(|name| !name.is_empty())
            .unwrap_or(id);
        ranked.push((
            entry.priority.unwrap_or(i64::MAX),
            index,
            AgentModelOption::new(id, label)
                .detail(entry.description.as_deref().map_or("", str::trim)),
        ));
    }
    ranked.sort_by_key(|(priority, index, _)| (*priority, *index));
    ranked.into_iter().map(|(_, _, option)| option).collect()
}

/// Parse `agy models` stdout (`<id>\t<display name>` or `<id>  <display name>`).
pub(crate) fn parse_antigravity_models_output(stdout: &str) -> Vec<AgentModelOption> {
    let mut options = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    for raw_line in stdout.lines() {
        // Spinner frames may write carriage returns before the final line.
        let line = raw_line.rsplit('\r').next().unwrap_or(raw_line).trim();
        if line.is_empty() {
            continue;
        }
        let (id, label) = if let Some((left, right)) = line.split_once('\t') {
            (left.trim(), right.trim())
        } else if let Some((left, right)) = line.split_once("  ") {
            (left.trim(), right.trim())
        } else {
            continue;
        };
        if id.is_empty()
            || id.contains(char::is_whitespace)
            || !is_safe_agent_option(id)
            || !seen.insert(id.to_owned())
        {
            continue;
        }
        let label = if label.is_empty() { id } else { label };
        options.push(AgentModelOption::new(id, label).group(model_vendor(id)));
    }
    options
}

/// Parse `grok models` stdout (`  - <id>` / `  * <id> (default)`). The starred
/// row is the model Grok Build starts when none is named.
pub(crate) fn parse_grok_models_output(stdout: &str) -> Vec<AgentModelOption> {
    let mut options = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    for raw_line in stdout.lines() {
        let trimmed = raw_line.trim();
        let (rest, cli_default) = match (trimmed.strip_prefix("- "), trimmed.strip_prefix("* ")) {
            (Some(rest), _) => (rest, false),
            (None, Some(rest)) => (rest, true),
            (None, None) => continue,
        };
        let Some(id) = rest.split_whitespace().next() else {
            continue;
        };
        if id.is_empty() || !is_safe_agent_option(id) || !seen.insert(id.to_owned()) {
            continue;
        }
        options.push(
            AgentModelOption::new(id, id)
                .group(model_vendor(id))
                .cli_default(cli_default),
        );
    }
    options
}

/// Merge discovered models with MRU history and the currently selected value.
pub(crate) fn merge_model_options(
    discovered: &[AgentModelOption],
    recent: &[String],
    current: &str,
) -> Vec<AgentModelOption> {
    let mut merged = Vec::with_capacity(discovered.len() + recent.len() + 1);
    let mut seen: HashSet<String> = HashSet::new();
    for option in discovered {
        if !option.id.is_empty()
            && is_safe_agent_option(&option.id)
            && seen.insert(option.id.clone())
        {
            merged.push(option.clone());
        }
    }
    for model in recent {
        let id = model.trim();
        if !id.is_empty() && is_safe_agent_option(id) && seen.insert(id.to_owned()) {
            merged.push(AgentModelOption::new(id, id).group(MODEL_GROUP_TYPED));
        }
    }
    let current = current.trim();
    if !current.is_empty() && is_safe_agent_option(current) && seen.insert(current.to_owned()) {
        merged.push(AgentModelOption::new(current, current).group(MODEL_GROUP_TYPED));
    }
    merged
}

/// One line of the model picker's list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ModelPickerRow<'a> {
    /// A section's heading.
    Header(&'a str),
    Model(&'a AgentModelOption),
}

/// How many recently used models lead a long list.
pub(crate) const MODEL_PICKER_RECENT_ROWS: usize = 3;
/// A list this long or shorter is read at a glance and needs no shortcuts.
const MODEL_PICKER_SHORT_LIST: usize = 8;

/// Whether every word of `query` is in the model's name, ID or description.
fn model_matches_query(option: &AgentModelOption, query: &str) -> bool {
    let haystack = format!("{} {} {}", option.label, option.id, option.detail).to_lowercase();
    query
        .to_lowercase()
        .split_whitespace()
        .all(|term| haystack.contains(term))
}

/// The picker's list for `query`: the models that match it, under their
/// sections in the order the CLI gave them, with the models nobody could place
/// last. With nothing typed, a long list is led by the ones used most recently.
pub(crate) fn model_picker_rows<'a>(
    options: &'a [AgentModelOption],
    recent: &[String],
    query: &str,
) -> Vec<ModelPickerRow<'a>> {
    let matched: Vec<&AgentModelOption> = options
        .iter()
        .filter(|option| model_matches_query(option, query))
        .collect();
    let mut rows = Vec::with_capacity(matched.len() + 8);
    if query.trim().is_empty() && options.len() > MODEL_PICKER_SHORT_LIST {
        let recent: Vec<&AgentModelOption> = recent
            .iter()
            .filter_map(|id| options.iter().find(|option| option.id == id.trim()))
            .take(MODEL_PICKER_RECENT_ROWS)
            .collect();
        if !recent.is_empty() {
            rows.push(ModelPickerRow::Header(tr("最近使ったモデル")));
            rows.extend(recent.into_iter().map(ModelPickerRow::Model));
        }
    }
    let mut groups: Vec<&str> = Vec::new();
    for option in &matched {
        if !groups.contains(&option.group.as_str()) {
            groups.push(option.group.as_str());
        }
    }
    // Named sections in the CLI's order (the sort is stable), then the models
    // with no section, then the ones a person typed.
    let rank = |group: &str| match group {
        MODEL_GROUP_TYPED => 2,
        "" => 1,
        _ => 0,
    };
    groups.sort_by_key(|group| rank(group));
    let named = groups.iter().any(|group| rank(group) == 0);
    // One plain list under nothing else is read without a heading.
    let headed = named || groups.len() > 1 || !rows.is_empty();
    for group in groups {
        if headed {
            rows.push(ModelPickerRow::Header(if group.is_empty() && !named {
                tr("すべてのモデル")
            } else {
                model_group_title(group)
            }));
        }
        rows.extend(
            matched
                .iter()
                .filter(|option| option.group == group)
                .map(|option| ModelPickerRow::Model(option)),
        );
    }
    rows
}

/// What was typed into the picker's search, when it can be used as a model
/// ID as it stands: one safe word that is not already a listed ID.
pub(crate) fn model_picker_typed_entry<'a>(
    options: &[AgentModelOption],
    query: &'a str,
) -> Option<&'a str> {
    let typed = query.trim();
    (!typed.is_empty()
        && !typed.contains(char::is_whitespace)
        && typed.chars().count() <= MAX_FIELD_STRING_LEN
        && is_safe_agent_option(typed)
        && options.iter().all(|option| option.id != typed))
    .then_some(typed)
}

/// Human-readable label for the selected model value in a picker.
pub(crate) fn model_picker_selected_label<'a>(
    selected: &'a str,
    options: &'a [AgentModelOption],
) -> &'a str {
    let trimmed = selected.trim();
    if trimmed.is_empty() {
        return tr("既定（CLI に任せる）");
    }
    options
        .iter()
        .find(|option| option.id == trimmed)
        .map(|option| option.label.as_str())
        .unwrap_or(trimmed)
}

fn codex_models_cache_path() -> Option<PathBuf> {
    if let Ok(codex_home) = std::env::var("CODEX_HOME") {
        let trimmed = codex_home.trim();
        if !trimmed.is_empty() {
            return Some(PathBuf::from(trimmed).join(CODEX_MODELS_CACHE_FILE));
        }
    }
    home_directory().map(|home| {
        home.join(CODEX_STORE_DIRECTORY)
            .join(CODEX_MODELS_CACHE_FILE)
    })
}

fn discover_codex_models() -> Vec<AgentModelOption> {
    let Some(path) = codex_models_cache_path() else {
        return Vec::new();
    };
    let Ok(metadata) = fs::metadata(&path) else {
        return Vec::new();
    };
    if metadata.len() > CODEX_MODELS_CACHE_MAX_BYTES {
        return Vec::new();
    }
    let Ok(contents) = fs::read_to_string(&path) else {
        return Vec::new();
    };
    parse_codex_models_cache(&contents)
}

fn run_models_subcommand(program: &str) -> Option<String> {
    let mut command = Command::new(program);
    command.arg("models").stdin(Stdio::null());
    let output = run_command_with_output_limit(
        &mut command,
        MODEL_DISCOVERY_TIMEOUT,
        MODEL_DISCOVERY_STDOUT_LIMIT,
        MODEL_DISCOVERY_STDERR_LIMIT,
    )
    .ok()?;
    if !output.output.status.success() {
        return None;
    }
    Some(String::from_utf8_lossy(&output.output.stdout).into_owned())
}

fn discover_agent_models(agent: &str) -> Vec<AgentModelOption> {
    match agent {
        "codex" => discover_codex_models(),
        "claude" => claude_model_options(),
        "gemini" => run_models_subcommand(ANTIGRAVITY_COMMAND)
            .map(|stdout| parse_antigravity_models_output(&stdout))
            .unwrap_or_default(),
        "grok" => run_models_subcommand("grok")
            .map(|stdout| parse_grok_models_output(&stdout))
            .unwrap_or_default(),
        _ => Vec::new(),
    }
}

/// Live cache of discovered models per agent, refreshed off the UI thread.
#[derive(Debug)]
pub(crate) struct AgentModelCatalog {
    models: HashMap<String, Vec<AgentModelOption>>,
    rx: Option<Receiver<HashMap<String, Vec<AgentModelOption>>>>,
    revision: u64,
}

impl Default for AgentModelCatalog {
    fn default() -> Self {
        let mut models = HashMap::new();
        models.insert("claude".to_owned(), claude_model_options());
        Self {
            models,
            rx: None,
            revision: 0,
        }
    }
}

impl AgentModelCatalog {
    pub(crate) fn is_refreshing(&self) -> bool {
        self.rx.is_some()
    }

    pub(crate) fn revision(&self) -> u64 {
        self.revision
    }

    pub(crate) fn options_for(&self, agent: &str) -> &[AgentModelOption] {
        self.models.get(agent).map(Vec::as_slice).unwrap_or(&[])
    }

    #[cfg(test)]
    pub(crate) fn set_for_test(&mut self, agent: &str, options: Vec<AgentModelOption>) {
        if self.models.get(agent) != Some(&options) {
            self.models.insert(agent.to_owned(), options);
            self.revision = self.revision.wrapping_add(1);
        }
    }

    /// Start an asynchronous refresh of model lists for every installed agent.
    /// Does nothing if a refresh is already running.
    pub(crate) fn start_refresh(&mut self, tools: &ToolStatus) {
        if self.rx.is_some() {
            return;
        }
        let mut targets: Vec<&'static str> = Vec::new();
        if tools.codex {
            targets.push("codex");
        }
        if tools.claude {
            targets.push("claude");
        }
        if tools.antigravity {
            targets.push("gemini");
        }
        if tools.grok {
            targets.push("grok");
        }
        if targets.is_empty() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let mut result = HashMap::new();
            std::thread::scope(|scope| {
                let handles: Vec<_> = targets
                    .into_iter()
                    .map(|agent| scope.spawn(move || (agent, discover_agent_models(agent))))
                    .collect();
                for handle in handles {
                    if let Ok((agent, discovered)) = handle.join() {
                        if !discovered.is_empty() {
                            result.insert(agent.to_owned(), discovered);
                        }
                    }
                }
            });
            let _ = tx.send(result);
        });
        self.rx = Some(rx);
    }

    /// Drain a finished background refresh. Returns `true` when the catalog
    /// changed so callers can repaint or push a fresh remote layout.
    pub(crate) fn poll(&mut self) -> bool {
        let Some(rx) = self.rx.as_ref() else {
            return false;
        };
        match rx.try_recv() {
            Ok(fetched) => {
                self.rx = None;
                let mut changed = false;
                for (agent, options) in fetched {
                    if self.models.get(&agent) != Some(&options) {
                        self.models.insert(agent, options);
                        changed = true;
                    }
                }
                if changed {
                    self.revision = self.revision.wrapping_add(1);
                }
                changed
            }
            Err(TryRecvError::Empty) => false,
            Err(TryRecvError::Disconnected) => {
                self.rx = None;
                false
            }
        }
    }
}
