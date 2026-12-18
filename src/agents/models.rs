//! Dynamic per-agent model catalog.
//!
//! Avoids hardcoding versioned model IDs by discovering available models from
//! each CLI's own source:
//! - Codex: reads `$CODEX_HOME/models_cache.json` (or `~/.codex/models_cache.json`)
//! - Antigravity (`gemini` / `agy`): runs `agy models`
//! - Grok Build (`grok`): runs `grok models`
//! - Claude Code (`claude`): version-independent official aliases (`opus`, `sonnet`,
//!   `haiku`, `fable`) that always resolve to the latest release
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

/// One selectable model for an agent CLI.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct AgentModelOption {
    /// Exact `--model` argument value passed to the CLI.
    pub(crate) id: String,
    /// Human-readable label shown in desktop and remote pickers.
    pub(crate) label: String,
}

impl AgentModelOption {
    pub(crate) fn new(id: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
        }
    }
}

/// Version-independent aliases Claude Code maps to its latest models.
pub(crate) fn claude_model_aliases() -> Vec<AgentModelOption> {
    [
        ("opus", "Opus"),
        ("sonnet", "Sonnet"),
        ("haiku", "Haiku"),
        ("fable", "Fable"),
    ]
    .into_iter()
    .map(|(id, label)| AgentModelOption::new(id, label))
    .collect()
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
            AgentModelOption::new(id, label),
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
        options.push(AgentModelOption::new(id, label));
    }
    options
}

/// Parse `grok models` stdout (`  - <id>` / `  * <id> (default)`).
pub(crate) fn parse_grok_models_output(stdout: &str) -> Vec<AgentModelOption> {
    let mut options = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    for raw_line in stdout.lines() {
        let trimmed = raw_line.trim();
        let Some(rest) = trimmed
            .strip_prefix("- ")
            .or_else(|| trimmed.strip_prefix("* "))
        else {
            continue;
        };
        let Some(id) = rest.split_whitespace().next() else {
            continue;
        };
        if id.is_empty() || !is_safe_agent_option(id) || !seen.insert(id.to_owned()) {
            continue;
        }
        options.push(AgentModelOption::new(id, id));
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
            merged.push(AgentModelOption::new(id, id));
        }
    }
    let current = current.trim();
    if !current.is_empty() && is_safe_agent_option(current) && seen.insert(current.to_owned()) {
        merged.push(AgentModelOption::new(current, current));
    }
    merged
}

/// Human-readable label for the selected model value in a ComboBox.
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
        "claude" => claude_model_aliases(),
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
}

impl Default for AgentModelCatalog {
    fn default() -> Self {
        let mut models = HashMap::new();
        models.insert("claude".to_owned(), claude_model_aliases());
        Self { models, rx: None }
    }
}

impl AgentModelCatalog {
    pub(crate) fn is_refreshing(&self) -> bool {
        self.rx.is_some()
    }

    pub(crate) fn options_for(&self, agent: &str) -> &[AgentModelOption] {
        self.models.get(agent).map(Vec::as_slice).unwrap_or(&[])
    }

    #[cfg(test)]
    pub(crate) fn set_for_test(&mut self, agent: &str, options: Vec<AgentModelOption>) {
        self.models.insert(agent.to_owned(), options);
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
        let spawned = std::thread::Builder::new()
            .name("operon-model-catalog".into())
            .spawn(move || {
                let mut result = HashMap::new();
                for agent in targets {
                    let discovered = discover_agent_models(agent);
                    if !discovered.is_empty() {
                        result.insert(agent.to_owned(), discovered);
                    }
                }
                let _ = tx.send(result);
            });
        if spawned.is_ok() {
            self.rx = Some(rx);
        }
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
