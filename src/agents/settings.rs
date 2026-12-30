//! Per-agent recent launch settings.
//!
//! When launching a session, users configure reasoning depth, permission flags,
//! target model, and execution mode. Rather than forcing re-entry on every new
//! session, project switch, or app restart, Operon records the most recently
//! configured options per agent in `recent-agent-settings.json` beside the store.

use crate::*;

/// The remembered launch options for one CLI agent.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub(crate) struct AgentLaunchSettings {
    #[serde(default)]
    pub(crate) model: String,
    #[serde(default)]
    pub(crate) mode: String,
    #[serde(default)]
    pub(crate) effort: String,
    #[serde(default)]
    pub(crate) flags: Vec<String>,
    #[serde(default)]
    pub(crate) custom_command: String,
    /// The switches typed beside the ticked ones (change 156). A file written
    /// before the field existed loads it empty.
    #[serde(default)]
    pub(crate) extra_args: String,
}

/// The collection of recent launch options for all agents, plus the last
/// selected agent.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub(crate) struct RecentAgentSettings {
    #[serde(default)]
    pub(crate) last_selected_agent: Option<String>,
    #[serde(default)]
    pub(crate) agents: HashMap<String, AgentLaunchSettings>,
    /// Set by 「この設定を毎回使う」 (change 138): what every new launch sheet
    /// opens with, untouched by the edits one launch makes.
    #[serde(default)]
    pub(crate) pinned: Option<PinnedLaunch>,
    /// What each handoff destination starts with, keyed by agent (change 180).
    /// A file written before the field existed loads it empty, which keeps the
    /// destination CLI's own defaults.
    #[serde(default)]
    pub(crate) handoff: HashMap<String, HandoffLaunchSettings>,
    /// Every combination 「理解したうえで起動する」 was ticked for, so the
    /// tick survives a project switch and a restart. Keyed by combination: an
    /// edit still asks again, and unticking removes the entry.
    #[serde(default)]
    pub(crate) acknowledged: Vec<LaunchAcknowledgement>,
    /// Recently used models per agent (MRU, newest first), merged with the
    /// live model catalog so typed or custom IDs stay one click away.
    #[serde(default)]
    pub(crate) recent_models: HashMap<String, Vec<String>>,
}

impl LaunchAcknowledgement {
    /// Whether this consent was given for exactly this combination. The sheet
    /// asks on every frame it is drawn, so nothing is copied to compare.
    pub(crate) fn covers(
        &self,
        agent: &str,
        mode: &str,
        flags: &[String],
        custom_command: &str,
        extra_args: &str,
    ) -> bool {
        self.agent == agent
            && self.mode.trim() == mode.trim()
            && self.custom_command.trim() == custom_command.trim()
            && self.extra_args.trim() == extra_args.trim()
            && flags_match_ignoring_order(&self.flags, flags)
    }
}

pub(crate) fn flags_match_ignoring_order(a: &[String], b: &[String]) -> bool {
    a.len() == b.len()
        && (a == b
            || a.iter().all(|flag| {
                a.iter().filter(|item| *item == flag).count()
                    == b.iter().filter(|item| *item == flag).count()
            }))
}

/// How many acknowledged combinations are kept; the oldest goes first.
pub(crate) const MAX_ACKNOWLEDGED_LAUNCHES: usize = 32;
/// How many recently used models are remembered per agent.
pub(crate) const MAX_RECENT_MODELS_PER_AGENT: usize = 12;

/// Record `model` at the front of `agent`'s MRU list when it is a valid
/// model option for that agent.
pub(crate) fn record_recent_model(settings: &mut RecentAgentSettings, agent: &str, model: &str) {
    if !agent_accepts_model(agent) {
        return;
    }
    let trimmed = model.trim();
    if trimmed.is_empty()
        || trimmed.chars().count() > MAX_FIELD_STRING_LEN
        || !is_safe_agent_option(trimmed)
    {
        return;
    }
    let list = settings.recent_models.entry(agent.to_owned()).or_default();
    list.retain(|existing| existing != trimmed);
    list.insert(0, trimmed.to_owned());
    list.truncate(MAX_RECENT_MODELS_PER_AGENT);
}

/// The model and reasoning depth one handoff destination starts with. Kept
/// apart from `AgentLaunchSettings`: a continuation is often meant to run on a
/// different model from everyday launches, and a handoff takes no mode or
/// switches.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub(crate) struct HandoffLaunchSettings {
    #[serde(default)]
    pub(crate) model: String,
    #[serde(default)]
    pub(crate) effort: String,
}

/// One whole launch combination a person chose to start every session with.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub(crate) struct PinnedLaunch {
    pub(crate) agent: String,
    pub(crate) settings: AgentLaunchSettings,
    #[serde(default)]
    pub(crate) account: Option<Uuid>,
    /// Whether the danger acknowledgement was given for exactly this
    /// combination when it was pinned. The person chose to carry it.
    #[serde(default)]
    pub(crate) acknowledged: bool,
}

pub(crate) fn recent_agent_settings_path(data_file: &Path) -> PathBuf {
    data_file
        .parent()
        .unwrap_or(Path::new("."))
        .join(RECENT_AGENT_SETTINGS_FILE_NAME)
}

/// A file that cannot be read or cannot be parsed returns empty settings, which
/// defaults gracefully to standard CLI behavior. Such a file is moved aside
/// first, so the next launch does not record its settings over it (change 337).
#[cfg(test)]
pub(crate) fn load_recent_agent_settings(data_file: &Path) -> RecentAgentSettings {
    load_recent_agent_settings_reporting(data_file).0
}

/// `load_recent_agent_settings`, and where a file it could not use was moved.
pub(crate) fn load_recent_agent_settings_reporting(
    data_file: &Path,
) -> (RecentAgentSettings, Option<PathBuf>) {
    let (settings, aside) = read_sidecar_or_set_aside::<RecentAgentSettings>(
        &recent_agent_settings_path(data_file),
        RECENT_AGENT_SETTINGS_FILE_MAX_BYTES,
    );
    (
        sanitized_recent_agent_settings(settings.unwrap_or_default()),
        aside,
    )
}

fn sanitized_recent_agent_settings(mut settings: RecentAgentSettings) -> RecentAgentSettings {
    // Sanitize loaded settings against currently known options for each agent.
    for (agent, launch_settings) in settings.agents.iter_mut() {
        sanitize_agent_launch_settings(agent, launch_settings);
    }
    settings.pinned = settings.pinned.take().and_then(sanitize_pinned_launch);
    settings
        .handoff
        .retain(|agent, _| FULL_HISTORY_RESTORE_TARGETS.contains(&agent.as_str()));
    for (agent, launch) in settings.handoff.iter_mut() {
        sanitize_handoff_launch_settings(agent, launch);
    }
    // Only agents this build knows; a combination the sanitiser would change
    // is not the one consent was given for, so it is dropped rather than fixed.
    settings.acknowledged.retain(|ack| {
        let known = AGENTS.contains(&ack.agent.as_str());
        let mut launch = AgentLaunchSettings {
            mode: ack.mode.clone(),
            flags: ack.flags.clone(),
            custom_command: ack.custom_command.clone(),
            extra_args: ack.extra_args.clone(),
            ..Default::default()
        };
        let written = launch.clone();
        sanitize_agent_launch_settings(&ack.agent, &mut launch);
        known && launch == written
    });
    let excess = settings
        .acknowledged
        .len()
        .saturating_sub(MAX_ACKNOWLEDGED_LAUNCHES);
    settings.acknowledged.drain(..excess);

    settings
        .recent_models
        .retain(|agent, _| agent_accepts_model(agent));
    for list in settings.recent_models.values_mut() {
        let mut seen: HashSet<String> = HashSet::new();
        let mut cleaned = Vec::new();
        for model in list.iter() {
            let trimmed = model.trim();
            if !trimmed.is_empty()
                && trimmed.chars().count() <= MAX_FIELD_STRING_LEN
                && is_safe_agent_option(trimmed)
                && seen.insert(trimmed.to_owned())
            {
                cleaned.push(trimmed.to_owned());
                if cleaned.len() >= MAX_RECENT_MODELS_PER_AGENT {
                    break;
                }
            }
        }
        *list = cleaned;
    }
    settings.recent_models.retain(|_, list| !list.is_empty());

    settings
}

pub(crate) const MAX_FIELD_STRING_LEN: usize = 1024;
const MAX_CUSTOM_COMMAND_LEN: usize = 4096;

/// Atomically write recent agent settings to disk.
pub(crate) fn save_recent_agent_settings(
    data_file: &Path,
    settings: &RecentAgentSettings,
) -> Result<()> {
    let path = recent_agent_settings_path(data_file);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let mut buffer = Vec::with_capacity(1024);
    serde_json::to_writer_pretty(&mut buffer, settings)?;
    buffer.push(b'\n');
    write_file_atomically(&path, &buffer)?.accept_best_effort_dir_sync();
    Ok(())
}

/// A pin for an agent this build does not know is dropped. One the sanitiser
/// had to change keeps the rest but loses its acknowledgement: that consent
/// was for the combination as it was written, not the one now held.
fn sanitize_pinned_launch(mut pinned: PinnedLaunch) -> Option<PinnedLaunch> {
    if !AGENTS.contains(&pinned.agent.as_str()) {
        return None;
    }
    let written = pinned.settings.clone();
    sanitize_agent_launch_settings(&pinned.agent, &mut pinned.settings);
    if pinned.settings != written {
        pinned.acknowledged = false;
    }
    Some(pinned)
}

/// Validate and prune obsolete, conflicting, or malformed options for an agent.
pub(crate) fn sanitize_agent_launch_settings(agent: &str, settings: &mut AgentLaunchSettings) {
    if agent == "custom" {
        settings.custom_command = settings
            .custom_command
            .chars()
            .take(MAX_CUSTOM_COMMAND_LEN)
            .collect::<String>()
            .trim()
            .to_owned();
        settings.model.clear();
        settings.mode.clear();
        settings.effort.clear();
        settings.flags.clear();
        settings.extra_args.clear();
        return;
    }

    settings.custom_command.clear();

    // A line the gate would refuse now is not one to offer again: the sheet
    // would open on a launch it cannot make. Refused whole, never cut — the
    // gate refuses an over-long line for exactly that reason.
    settings.extra_args = settings.extra_args.trim().to_owned();
    if typed_launch_arguments(agent, &settings.extra_args).is_err() {
        settings.extra_args.clear();
    }

    settings.model = settings
        .model
        .chars()
        .take(MAX_FIELD_STRING_LEN)
        .collect::<String>()
        .trim()
        .to_owned();
    if !agent_accepts_model(agent) {
        settings.model.clear();
    }

    // Verify mode is known.
    let modes = agent_mode_options(agent);
    let trimmed_mode = settings.mode.trim();
    if !trimmed_mode.is_empty() && modes.contains(&trimmed_mode) {
        settings.mode = trimmed_mode.to_owned();
    } else {
        settings.mode.clear();
    }

    // Verify effort is known.
    let efforts = agent_effort_options(agent);
    let trimmed_effort = settings.effort.trim();
    if !trimmed_effort.is_empty() && efforts.contains(&trimmed_effort) {
        settings.effort = trimmed_effort.to_owned();
    } else {
        settings.effort.clear();
    }

    // Filter flags to only known ones that do not conflict with the chosen mode.
    let mut seen_groups: HashSet<String> = HashSet::new();
    let mut seen_flags: HashSet<String> = HashSet::new();
    let mut sanitized_flags = Vec::new();

    for id in &settings.flags {
        let trimmed_id = id.trim();
        if seen_flags.contains(trimmed_id) {
            continue;
        }
        if let Some(flag) = agent_flag(agent, trimmed_id) {
            if flag.conflicts_with_mode && !settings.mode.is_empty() {
                continue;
            }
            if !flag.group.is_empty() {
                if seen_groups.contains(flag.group) {
                    continue;
                }
                seen_groups.insert(flag.group.to_owned());
            }
            seen_flags.insert(trimmed_id.to_owned());
            sanitized_flags.push(trimmed_id.to_owned());
        }
    }

    settings.flags = sanitized_flags;
}

/// A model the launch gate would refuse, or one longer than a field holds, is
/// dropped whole rather than cut: a cut name is a model nobody chose. An effort
/// the destination does not list is dropped too.
pub(crate) fn sanitize_handoff_launch_settings(agent: &str, settings: &mut HandoffLaunchSettings) {
    let model = settings.model.trim();
    settings.model = if agent_accepts_model(agent)
        && model.chars().count() <= MAX_FIELD_STRING_LEN
        && is_safe_agent_option(model)
    {
        model.to_owned()
    } else {
        String::new()
    };
    let effort = settings.effort.trim();
    settings.effort = if agent_effort_options(agent).contains(&effort) {
        effort.to_owned()
    } else {
        String::new()
    };
}

/// The chosen options as the session menu names them, or `None` when both are
/// left to the CLI.
pub(crate) fn handoff_launch_summary(settings: &HandoffLaunchSettings) -> Option<String> {
    let chosen = [settings.model.trim(), settings.effort.trim()]
        .into_iter()
        .filter(|value| !value.is_empty())
        .collect::<Vec<_>>();
    (!chosen.is_empty()).then(|| chosen.join(" · "))
}

/// The session menu's entry for one destination. The options are set in the
/// history tab, so the menu says which ones it will use rather than hiding them.
pub(crate) fn handoff_menu_label(agent: &str, settings: Option<&HandoffLaunchSettings>) -> String {
    let name = agent_choice_copy(agent).0;
    match settings.and_then(handoff_launch_summary) {
        Some(launch) => tf!("{p0} へ Handoff（{launch}）", p0 = name, launch = launch),
        None => tf!("{p0} へ Handoff", p0 = name),
    }
}
