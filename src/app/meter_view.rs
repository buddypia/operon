//! Live per-session runtime meter and 7-day cross-agent efficiency card
//! (change 333).
//!
//! Kept beside `src/app/ports_view.rs` so `src/app.rs` and `src/app/screens.rs`
//! stay within the module-size band. All disk reads happen on the background
//! worker via `refresh_meter_snapshot`; nothing drawn here touches the
//! filesystem.

use crate::*;
use std::sync::{Mutex, PoisonError};

/// A branch can change without any hint saying so, so an unchanged hint is
/// resolved again after this long.
pub(crate) const WORKSPACE_SYNC_TTL: Duration = Duration::from_secs(30);

/// What the jobs in this module keep between runs.
#[derive(Default)]
pub(crate) struct MeterJobs {
    last_poll: Option<Instant>,
    /// Shared with the one meter job in flight; the UI thread never locks it.
    index: Arc<Mutex<MeterIndex>>,
    pub(crate) workspace_syncs: HashMap<Uuid, WorkspaceSyncMemo>,
}

/// The last workspace hint resolved for a session, and the one that arrived
/// while it was still being resolved.
#[derive(Default)]
pub(crate) struct WorkspaceSyncMemo {
    at: Option<Instant>,
    directory: Option<PathBuf>,
    branch: Option<String>,
    worktree_mention: Option<String>,
    pub(crate) pending: Option<HookWorkspaceHint>,
}

/// Status lines repeat the same place many times a minute. Only the fields that
/// can change the answer are compared.
fn hint_directory(hint: &HookWorkspaceHint) -> Option<&Path> {
    hint.explicit_path.as_deref().or(hint.cwd.as_deref())
}

fn worktree_mention(hint: &HookWorkspaceHint) -> Option<&str> {
    hint.mentions_worktree
        .then(|| hint.command.as_deref().unwrap_or_default())
}

fn switches_branch(hint: &HookWorkspaceHint) -> bool {
    hint.command.as_deref().is_some_and(|command| {
        command.contains("git ") && (command.contains(" switch ") || command.contains(" checkout "))
    })
}

impl MeterJobs {
    /// A turn can change the branch in ways no hint tells — `gh pr checkout`, a
    /// script — so the last hint of a turn is always resolved.
    pub(crate) fn recheck_workspace(&mut self, session_id: Uuid) {
        if let Some(memo) = self.workspace_syncs.get_mut(&session_id) {
            memo.at = None;
        }
    }

    pub(crate) fn force_refresh(&mut self) {
        self.last_poll = None;
    }
}

impl WorkspaceSyncMemo {
    pub(crate) fn needs_sync(&self, hint: &HookWorkspaceHint, now: Instant) -> bool {
        self.at
            .is_none_or(|at| now.saturating_duration_since(at) >= WORKSPACE_SYNC_TTL)
            || self.directory.as_deref() != hint_directory(hint)
            || self.branch != hint.explicit_branch
            || worktree_mention(hint)
                .is_some_and(|mention| self.worktree_mention.as_deref() != Some(mention))
            || switches_branch(hint)
    }

    pub(crate) fn record(&mut self, hint: &HookWorkspaceHint, now: Instant) {
        self.at = Some(now);
        self.directory = hint_directory(hint).map(Path::to_path_buf);
        self.branch = hint.explicit_branch.clone();
        if let Some(mention) = worktree_mention(hint) {
            self.worktree_mention = Some(mention.to_owned());
        }
        self.pending = None;
    }

    /// Keep the newest hint that says something the running one does not. A
    /// repeat of the running one means an older pending move was undone, unless
    /// that one announced a worktree or branch change.
    pub(crate) fn defer(&mut self, hint: HookWorkspaceHint, now: Instant) {
        if self.needs_sync(&hint, now) {
            self.pending = Some(hint);
        } else if !self
            .pending
            .as_ref()
            .is_some_and(|pending| pending.mentions_worktree || switches_branch(pending))
        {
            self.pending = None;
        }
    }
}

/// A session meter's facts in the order its header writes them, each in its ink.
fn meter_facts(meter: &SessionMeter, palette: &Palette) -> Vec<(String, Color32)> {
    let mut facts = Vec::new();
    if meter.last_context_tokens > 0 {
        let context = format_compact_tokens(meter.last_context_tokens);
        let text = match meter.context_percent() {
            Some(percent) => format!("{ICON_QUOTA} {context} ({percent}%)"),
            None => format!("{ICON_TOKENS} {context}"),
        };
        let ink = if meter.is_context_high() {
            palette.warning
        } else {
            palette.text_muted
        };
        facts.push((text, ink));
    } else if meter.input_tokens > 0 {
        let tokens = format_compact_tokens(meter.input_tokens);
        facts.push((format!("{ICON_TOKENS} {tokens}"), palette.text_muted));
    }
    if let Some(cache) = meter.cache_hit_percent() {
        let ink = if cache >= 75 {
            palette.success
        } else {
            palette.text_muted
        };
        facts.push((format!("{ICON_CACHE} {cache}%"), ink));
    }
    if let Some(cost) = meter.cost_usd {
        facts.push((
            format!("{ICON_COST} {}", format_usd(cost)),
            palette.text_muted,
        ));
    }
    facts
}

impl OperonApp {
    /// Schedule a local-only meter refresh when its interval has elapsed.
    pub(crate) fn poll_meter_when_due(&mut self, focused: bool, now: Instant) {
        if self.background_tasks.contains(&BackgroundKey::MeterRefresh) {
            return;
        }
        let interval = if focused {
            METER_POLL_INTERVAL
        } else {
            METER_POLL_INTERVAL_UNFOCUSED
        };
        if self
            .meter_jobs
            .last_poll
            .is_some_and(|last| now.saturating_duration_since(last) < interval)
        {
            return;
        }
        self.meter_jobs.last_poll = Some(now);
        let targets: Vec<MeterTarget> = self
            .store
            .sessions
            .iter()
            .filter_map(|session| {
                let provider = cli_provider_for_agent(&session.agent)?;
                if provider == CliProvider::Gemini {
                    return None;
                }
                let workspace = session
                    .native_session_cwd
                    .clone()
                    .or_else(|| session.worktree_path.clone())
                    .or_else(|| {
                        self.store
                            .projects
                            .iter()
                            .find(|p| p.id == session.project_id)
                            .and_then(Project::launch_directory)
                    })
                    .unwrap_or_default();
                let native_id = session.native_session_id.clone().or_else(|| {
                    native_session_id_from_agent_command(provider, &session.agent_command)
                });
                Some(MeterTarget {
                    session_id: session.id,
                    provider,
                    explicit_path: session.native_session_path.clone(),
                    native_id,
                    workspace,
                })
            })
            .collect();
        let index = Arc::clone(&self.meter_jobs.index);
        self.spawn_background(BackgroundKey::MeterRefresh, move || {
            let mut index = index.lock().unwrap_or_else(PoisonError::into_inner);
            BackgroundResult::MeterRefreshed(refresh_meter_snapshot(&mut index, &targets))
        });
    }

    /// Compact runtime meter in a session pane's header: context fullness,
    /// prompt cache hit rate, and estimated cost, each led by its semantic
    /// icon. Drawn quietly when data exists; omitted otherwise.
    pub(crate) fn ui_session_meter(&self, ui: &mut egui::Ui, palette: &Palette, session: &Session) {
        let Some(meter) = self.meter.by_session.get(&session.id) else {
            return;
        };
        for (text, ink) in meter_facts(meter, palette) {
            meta_separator(ui, palette);
            ui.label(RichText::new(text).size(11.5).color(ink))
                .on_hover_ui(|ui| {
                    ui.label(session_meter_tooltip(meter));
                });
        }
    }

    /// How wide that meter is after its first dot, or `None` with nothing to
    /// say (change 430).
    pub(crate) fn session_meter_width(
        &self,
        ui: &egui::Ui,
        palette: &Palette,
        session: &Session,
    ) -> Option<f32> {
        let facts = meter_facts(self.meter.by_session.get(&session.id)?, palette);
        let dot = text_width(ui, "·", 12.0) + 2.0 * ui.spacing().item_spacing.x;
        let gaps = facts.len().checked_sub(1)? as f32 * dot;
        let words: f32 = facts
            .iter()
            .map(|(text, _)| text_width(ui, text, 11.5))
            .sum();
        Some(words + gaps)
    }

    /// Compact 7-day local efficiency comparison across Codex CLI and Claude
    /// Code on the Home screen. Drawn only when local logs hold
    /// activity in the window.
    pub(crate) fn ui_home_efficiency_summary(&self, ui: &mut egui::Ui, palette: &Palette) {
        if self.meter.summary.rows.is_empty() {
            return;
        }
        ui.add_space(SPACE_MD);
        wide_card(ui, palette, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    RichText::new(format!(
                        "{ICON_QUOTA} {}",
                        tf!(
                            "直近 {days} 日間のエージェント効率",
                            days = self.meter.summary.window_days
                        )
                    ))
                    .size(13.5)
                    .strong()
                    .color(palette.text_strong),
                );
                let source = format!(
                    "{ICON_LOCAL_SAFE} {}",
                    tr("ローカルログ集計（API 単価換算）")
                );
                let room = text_width(ui, &source, 11.5);
                keep_together(ui, room);
                ui.label(RichText::new(source).size(11.5).color(palette.text_muted));
            });
            ui.add_space(SPACE_XS);
            for row in &self.meter.summary.rows {
                efficiency_row(ui, palette, row);
            }
        });
    }
}

/// One CLI of that card: who, what it did, and at the right end what it would
/// have cost. Where the row has no room for all of it, what it did goes under
/// the name (change 430).
fn efficiency_row(ui: &mut egui::Ui, palette: &Palette, row: &HarnessStatsRow) {
    const ICON: f32 = 16.0;
    let mut facts = vec![
        (tf!("{n} セッション", n = row.sessions), palette.text_muted),
        (
            format!(
                "{ICON_TOKENS} {}",
                tf!(
                    "入力 {tokens}",
                    tokens = format_compact_tokens(row.input_tokens)
                )
            ),
            palette.text_muted,
        ),
    ];
    if let Some(cache) = row.cache_hit_percent() {
        let ink = if cache >= 75 {
            palette.success
        } else {
            palette.text_muted
        };
        let words = tf!("キャッシュ {pct}%", pct = cache);
        facts.push((format!("{ICON_CACHE} {words}"), ink));
    }
    let cost = if row.unpriced_tokens > 0 && row.cost_usd == 0.0 {
        tr("単価未登録").to_owned()
    } else if let Some(avg) = row.avg_cost_per_session() {
        tf!(
            "{total}（平均 {avg}/件）",
            total = format_usd(row.cost_usd),
            avg = format_usd(avg)
        )
    } else {
        format_usd(row.cost_usd)
    };
    let cost = format!("{ICON_COST} {cost}");
    let gap = ui.spacing().item_spacing.x;
    let dot = gap + text_width(ui, "·", 12.0) + gap;
    let words: f32 = facts
        .iter()
        .map(|(text, _)| dot + text_width(ui, text, 12.0))
        .sum();
    let ends = text_width(ui, row.provider.label(), 12.5) + gap + text_width(ui, &cost, 12.0);
    let beside = ICON + gap + words + ends <= ui.available_width();
    let fact = |ui: &mut egui::Ui, (text, ink): &(String, Color32)| {
        ui.label(RichText::new(text).size(12.0).color(*ink));
    };
    title_row(
        ui,
        |ui| {
            ui.label(
                RichText::new(cost)
                    .size(12.0)
                    .strong()
                    .color(palette.text_strong),
            );
        },
        |ui| {
            agent_icon(ui, row.provider.agent(), ICON);
            ui.label(
                RichText::new(row.provider.label())
                    .size(12.5)
                    .strong()
                    .color(palette.text),
            );
            for each in facts.iter().filter(|_| beside) {
                meta_separator(ui, palette);
                fact(ui, each);
            }
        },
    );
    if !beside {
        ui.horizontal(|ui| {
            ui.add_space(ICON + gap);
            for (index, each) in facts.iter().enumerate() {
                if index > 0 {
                    meta_separator(ui, palette);
                }
                fact(ui, each);
            }
        });
    }
}

pub(crate) fn session_meter_tooltip(meter: &SessionMeter) -> String {
    let mut lines = Vec::new();
    if let Some(model) = &meter.model {
        lines.push(tf!("モデル: {model}", model = model));
    }
    if meter.last_context_tokens > 0 {
        let ctx = format_compact_tokens(meter.last_context_tokens);
        if let (Some(win), Some(pct)) = (meter.context_window, meter.context_percent()) {
            lines.push(tf!(
                "コンテキスト: {ctx} / {win} ({pct}%)",
                ctx = ctx,
                win = format_compact_tokens(win),
                pct = pct
            ));
        } else {
            lines.push(tf!("コンテキスト: {ctx}", ctx = ctx));
        }
    }
    lines.push(tf!(
        "呼び出し: {calls} 回 · 入力 {inp} · 出力 {out}",
        calls = meter.calls,
        inp = format_compact_tokens(meter.input_tokens),
        out = format_compact_tokens(meter.output_tokens)
    ));
    if let Some(cache) = meter.cache_hit_percent() {
        lines.push(tf!(
            "プロンプトキャッシュ: {pct}% ({cached})",
            pct = cache,
            cached = format_compact_tokens(meter.cached_tokens)
        ));
    }
    if let Some(cost) = meter.cost_usd {
        lines.push(tf!(
            "推定コスト（API 単価）: {cost}",
            cost = format_usd(cost)
        ));
    }
    lines.join("\n")
}

impl OperonApp {
    pub(crate) fn save_hook_preferences(&mut self) {
        self.hook_settings.enabled = self.hooks_enabled;
        if let Err(error) = save_hook_settings(&self.data_file, &self.hook_settings) {
            self.notice_failed(tf!(
                "フック設定を保存できませんでした: {error}",
                error = error
            ));
        }
    }

    pub(crate) fn dismiss_hook_setup_banner(&mut self) {
        self.hook_settings.setup_completed = true;
        self.save_hook_preferences();
    }

    pub(crate) fn apply_hook_setup(&mut self, ctx: &egui::Context, enabled: bool) {
        self.hook_settings.setup_completed = true;
        self.hooks_enabled = enabled;
        self.hook_settings.enabled = enabled;
        if enabled {
            self.bind_hook_listener(ctx);
        }
        self.request_hook_apply(enabled);
    }

    /// Reads what a pass came to back into the app.
    pub(crate) fn finish_hook_apply(&mut self, applied: HookApply) {
        // The names of Operon's blocks in Codex's config are new with every
        // pass. A preference saved without them would forget them, and
        // switching the hooks off would leave the blocks behind (change 430).
        self.hook_settings
            .codex_trust_keys
            .clone_from(&applied.settings.codex_trust_keys);
        // Only a failure is worth interrupting for: a CLI that is simply not
        // installed is a row in Settings, not a notice.
        let failed = applied
            .installs
            .iter()
            .find_map(|install| match &install.state {
                HookInstallState::Failed(error) => Some((install.provider.label(), error)),
                _ => None,
            });
        if let Some((cli, error)) = failed {
            self.notice_failed(tf!(
                "{p0} のフックを登録できませんでした: {error}",
                p0 = cli,
                error = error
            ));
        } else if let Err(error) = &applied.saved {
            self.notice_failed(tf!(
                "フック設定を保存できませんでした: {error}",
                error = error
            ));
        }
        self.hook_installs = applied.installs;
        if std::mem::take(&mut self.hook_apply_again) {
            self.request_hook_apply(self.hooks_enabled);
        } else if applied.saved.is_ok() && self.hook_settings != applied.settings {
            // A box ticked during the pass was saved, and the pass wrote the
            // settings of its start over it.
            self.save_hook_preferences();
        }
    }

    pub(crate) fn request_codex_tui_statusline_apply(&mut self) {
        if self
            .background_tasks
            .contains(&BackgroundKey::CodexStatusLineApply)
        {
            return;
        }
        let Some(home) = std::env::var_os("HOME").map(PathBuf::from) else {
            return;
        };
        let accounts = self.accounts.clone();
        self.spawn_background(BackgroundKey::CodexStatusLineApply, move || {
            let result = install_codex_tui_statusline(&home, &accounts)
                .map_err(|error| format!("{error:#}"));
            BackgroundResult::CodexStatusLineApplied { result }
        });
    }

    /// Probes a session's real git worktree and branch off the UI thread after
    /// a hook or statusLine hint arrives.
    pub(crate) fn request_session_workspace_sync(
        &mut self,
        session_id: Uuid,
        hint: HookWorkspaceHint,
    ) {
        if !self.hook_settings.auto_rename_tab_on_worktree
            && !self.hook_settings.auto_sync_worktree_path
        {
            return;
        }
        let now = Instant::now();
        let in_flight = self
            .background_tasks
            .contains(&BackgroundKey::SessionWorkspaceSync(session_id));
        let memo = self
            .meter_jobs
            .workspace_syncs
            .entry(session_id)
            .or_default();
        if in_flight {
            memo.defer(hint, now);
            return;
        }
        if !memo.needs_sync(&hint, now) {
            return;
        }
        memo.record(&hint, now);
        let Some(session) = self.store.sessions.iter().find(|s| s.id == session_id) else {
            return;
        };
        let project_id = session.project_id;
        let Some(project_path) = self
            .store
            .projects
            .iter()
            .find(|p| p.id == project_id && p.has_folder())
            .map(|p| p.path.clone())
        else {
            return;
        };
        let tmux_name = session.tmux_name.clone();
        let current_worktree = session.worktree_path.clone();
        let sibling_worktrees: Vec<PathBuf> = self
            .store
            .sessions
            .iter()
            .filter(|s| s.project_id == project_id && s.id != session_id)
            .filter_map(|s| s.worktree_path.clone())
            .collect();
        self.spawn_background(BackgroundKey::SessionWorkspaceSync(session_id), move || {
            let normalized_project = project_path
                .canonicalize()
                .unwrap_or_else(|_| project_path.clone());
            let resolve_relative = |path: PathBuf| -> PathBuf {
                if path.is_absolute() {
                    path
                } else {
                    hint.cwd
                        .as_deref()
                        .or(current_worktree.as_deref())
                        .unwrap_or(&project_path)
                        .join(path)
                }
            };
            let pane_cwd = || {
                let mut command = tmux_command();
                command.args([
                    "display-message",
                    "-p",
                    "-t",
                    &tmux_name,
                    "#{pane_current_path}",
                ]);
                run_tmux(&mut command, Duration::from_secs(2))
                    .ok()
                    .filter(|out| out.status.success())
                    .map(|out| String::from_utf8_lossy(&out.stdout).trim().to_owned())
                    .filter(|text| !text.is_empty())
                    .map(PathBuf::from)
            };
            let candidate = hint
                .explicit_path
                .map(resolve_relative)
                .filter(|p| p.is_dir())
                .or_else(|| hint.cwd.clone().filter(|p| p.is_dir()))
                .or_else(|| pane_cwd().filter(|p| p.is_dir()))
                .or_else(|| current_worktree.clone().filter(|p| p.is_dir()));
            let mut resolved = candidate
                .as_deref()
                .and_then(resolve_git_toplevel)
                .or_else(|| {
                    candidate
                        .as_deref()
                        .map(|p| p.canonicalize().unwrap_or_else(|_| p.to_path_buf()))
                });
            // `cd`-less worktree creation fallback: if the agent stayed in the
            // main project root but just created/entered a worktree, pick the
            // matching unclaimed linked worktree when unambiguous.
            if hint.mentions_worktree && resolved.as_deref() == Some(normalized_project.as_path()) {
                if let Ok(worktrees) = list_worktrees(&project_path) {
                    let claimed_worktrees: HashSet<PathBuf> = sibling_worktrees
                        .into_iter()
                        .map(|p| p.canonicalize().unwrap_or(p))
                        .collect();
                    let unclaimed: Vec<Worktree> = worktrees
                        .into_iter()
                        .filter(|wt| !wt.is_main && !claimed_worktrees.contains(&wt.path))
                        .collect();
                    let cmd_lower = hint
                        .command
                        .as_deref()
                        .map(str::to_ascii_lowercase)
                        .unwrap_or_default();
                    let matched = unclaimed.iter().find(|wt| {
                        let branch_match = wt.branch.as_deref().is_some_and(|b| {
                            !cmd_lower.is_empty()
                                && (cmd_lower.contains(&b.to_ascii_lowercase())
                                    || cmd_lower.contains(
                                        &format_branch_tab_name(b, true).to_ascii_lowercase(),
                                    ))
                        });
                        let dir_match =
                            wt.path
                                .file_name()
                                .and_then(|n| n.to_str())
                                .is_some_and(|name| {
                                    !cmd_lower.is_empty()
                                        && cmd_lower.contains(&name.to_ascii_lowercase())
                                });
                        branch_match || dir_match
                    });
                    if let Some(wt) = matched {
                        resolved = Some(wt.path.clone());
                    } else if unclaimed.len() == 1 {
                        resolved = Some(unclaimed[0].path.clone());
                    }
                }
            }
            let Some(resolved_path) = resolved else {
                return BackgroundResult::SessionWorkspaceSynced {
                    session_id,
                    worktree_path: None,
                    branch: None,
                    is_mainline: true,
                    is_linked_worktree: false,
                };
            };
            if !is_allowed_session_path(&project_path, &resolved_path) {
                return BackgroundResult::SessionWorkspaceSynced {
                    session_id,
                    worktree_path: None,
                    branch: None,
                    is_mainline: true,
                    is_linked_worktree: false,
                };
            }
            let branch = git_branch(&resolved_path)
                .ok()
                .filter(|b| !b.trim().is_empty())
                .or(hint.explicit_branch);
            let is_mainline = branch
                .as_deref()
                .is_none_or(|b| is_mainline_branch(&project_path, b));
            let is_linked_worktree = resolved_path != normalized_project;
            BackgroundResult::SessionWorkspaceSynced {
                session_id,
                worktree_path: Some(resolved_path),
                branch,
                is_mainline,
                is_linked_worktree,
            }
        });
    }

    pub(crate) fn finish_session_workspace_sync(
        &mut self,
        session_id: Uuid,
        worktree_path: Option<PathBuf>,
        branch: Option<String>,
        is_mainline: bool,
        is_linked_worktree: bool,
    ) {
        self.apply_session_workspace_sync(
            session_id,
            worktree_path,
            branch,
            is_mainline,
            is_linked_worktree,
        );
        let pending = self
            .meter_jobs
            .workspace_syncs
            .get_mut(&session_id)
            .and_then(|memo| memo.pending.take());
        if let Some(hint) = pending {
            self.request_session_workspace_sync(session_id, hint);
        }
    }

    fn apply_session_workspace_sync(
        &mut self,
        session_id: Uuid,
        worktree_path: Option<PathBuf>,
        branch: Option<String>,
        is_mainline: bool,
        is_linked_worktree: bool,
    ) {
        let Some(ref resolved_path) = worktree_path else {
            return;
        };
        let previous_store = self.store.clone();
        let mut changed = false;
        let mut workspace_changed = false;
        let mut project_id = None;
        if let Some(session) = self
            .store
            .sessions
            .iter_mut()
            .find(|session| session.id == session_id)
        {
            project_id = Some(session.project_id);
            if self.hook_settings.auto_sync_worktree_path {
                if session.worktree_path.as_deref() != Some(resolved_path.as_path()) {
                    if cli_provider_for_agent(&session.agent).is_some()
                        && session.native_session_cwd.is_none()
                    {
                        session.native_session_cwd = session.worktree_path.clone();
                    }
                    session.worktree_path = Some(resolved_path.clone());
                    changed = true;
                    workspace_changed = true;
                }
                if branch.is_some() && session.branch != branch {
                    session.branch = branch.clone();
                    changed = true;
                    workspace_changed = true;
                }
            }
            if self.hook_settings.auto_rename_tab_on_worktree
                && session_eligible_for_auto_rename(session)
            {
                let desired_name = if !is_mainline {
                    branch.as_deref().map(|b| {
                        format_branch_tab_name(b, self.hook_settings.shorten_branch_tab_name)
                    })
                } else if is_linked_worktree && branch.is_none() {
                    resolved_path
                        .file_name()
                        .and_then(|n| n.to_str())
                        .map(str::to_owned)
                } else {
                    None
                };
                if let Some(new_name) = desired_name.filter(|n| !n.trim().is_empty()) {
                    if session.name != new_name || !session.auto_named {
                        session.name = new_name;
                        session.auto_named = true;
                        changed = true;
                    }
                }
            }
        }
        if changed && !self.persist() {
            self.store = previous_store;
            // Nothing was applied, so the next hint must be resolved again.
            if let Some(memo) = self.meter_jobs.workspace_syncs.get_mut(&session_id) {
                memo.at = None;
            }
            return;
        }
        if workspace_changed && self.selected_session == Some(session_id) {
            if let Some(project) =
                project_id.and_then(|id| self.store.projects.iter().find(|p| p.id == id).cloned())
            {
                self.request_git_changes(&project);
                self.request_git_diff(&project, None);
                self.request_worktrees(&project);
            }
        }
    }

    /// The offer to set the CLI hooks up, over every page but Settings until it
    /// is taken or closed.
    pub(crate) fn ui_hooks_setup_banner(&mut self, root: &mut egui::Ui, palette: &Palette) {
        if self.hook_settings.setup_completed
            || self.hooks_enabled
            || self.tools.available_agent_count() == 0
            || self.page == Page::Settings
        {
            return;
        }
        let ctx_for_setup = root.ctx().clone();
        // The margin the central panel has, and the fill, so that the notice
        // stands on the page and lines up with what is under it.
        let margin = egui::Margin {
            bottom: 0,
            ..egui::Margin::same(SPACE_SM as i8)
        };
        let frame = egui::Frame::new().fill(palette.panel).inner_margin(margin);
        let words = tr("CLI フックを設定すると、状態検知・worktree のタブ名自動変更・使用量表示が有効になります。");
        egui::Panel::top("hooks-setup-banner")
            .resizable(false)
            .show_separator_line(false)
            .frame(frame)
            .show(root, |ui| {
                let room = ui.available_width();
                let width = if self.page.has_session_column() {
                    room
                } else {
                    page_column_width(room)
                };
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    ui.add_space((room - width) / 2.0);
                    let column = egui::vec2(width, 0.0);
                    ui.allocate_ui_with_layout(
                        column,
                        egui::Layout::top_down(egui::Align::LEFT),
                        |ui| {
                            ui.spacing_mut().item_spacing = egui::Vec2::splat(SPACE_SM);
                            banner_frame(ui, palette, palette.info, |ui| {
                                let close = Some(tr("この通知を閉じる"));
                                if notice_row(
                                    ui,
                                    palette,
                                    ICON_NOTICE,
                                    palette.info,
                                    words,
                                    true,
                                    close,
                                ) {
                                    self.dismiss_hook_setup_banner();
                                }
                                banner_actions(ui, |ui| {
                                    if icon_text_button(ui, ICON_START, tr("自動設定")).clicked()
                                    {
                                        self.apply_hook_setup(&ctx_for_setup, true);
                                    }
                                    if secondary_button(ui, tr("詳細を見る")).clicked() {
                                        self.open_settings(SettingsSection::Agents);
                                    }
                                });
                            });
                        },
                    );
                });
            });
    }

    pub(crate) fn ui_hooks_setup_card(
        &mut self,
        ui: &mut egui::Ui,
        palette: &Palette,
        tools: &ToolStatus,
    ) {
        wide_card(ui, palette, |ui| {
            section_title(ui, palette, tr("CLI フック・StatusLine セットアップ"));
            ui.label(
                RichText::new(tr("導入すると次の機能が使えるようになります:"))
                    .size(12.5)
                    .color(palette.text),
            );
            for reason in [
                tr("エージェントの作業中・承認待ち・完了をリアルタイムで検知して通知"),
                tr("worktree やブランチの作成・切り替え時にタブ名と「変更」「ファイル」の作業パスを自動同期"),
                tr("Claude Code・Antigravity の StatusLine から使用量や worktree 情報をローカル取得"),
            ] {
                list_point(ui, palette, reason, 12.0);
            }
            ui.add_space(SPACE_XS);
            ui.label(
                RichText::new(tr(
                    "ローカルの Unix ソケットのみで通信し、外部へ送信しません。既存のユーザー設定は保持し、初回変更前に .operon.bak を作成します。",
                ))
                .small()
                .color(palette.text_muted),
            );
            ui.add_space(SPACE_XS);
            let toggle_label = if self.hook_files_preview_open {
                tr("変更対象の設定ファイルを隠す")
            } else {
                tr("変更対象の設定ファイルを表示")
            };
            if secondary_button(ui, toggle_label).clicked() {
                self.hook_files_preview_open = !self.hook_files_preview_open;
            }
            if self.hook_files_preview_open {
                let home = std::env::var_os("HOME").map(PathBuf::from);
                if let Some(home) = home {
                    let targets = hook_target_files(
                        &home,
                        tools,
                        &self.accounts,
                        self.hook_settings.statusline_mode,
                    );
                    if targets.is_empty() {
                        ui.label(
                            RichText::new(tr("対象となるインストール済み CLI が見つかりません。"))
                                .small()
                                .color(palette.text_muted),
                        );
                    } else {
                        for (provider, path) in targets {
                            ui.label(
                                RichText::new(format!(
                                    "{}: {}",
                                    provider.label(),
                                    friendly_path(&path)
                                ))
                                .monospace()
                                .size(11.5)
                                .color(palette.text_muted),
                            );
                        }
                    }
                }
            }
            ui.add_space(SPACE_SM);
            let ctx_for_setup = ui.ctx().clone();
            ui.horizontal_wrapped(|ui| {
                let mut hooks_enabled = self.hooks_enabled;
                if choice_mark(ui, palette, |ui| {
                    ui.checkbox(
                        &mut hooks_enabled,
                        tr("エージェント CLI のフックで状態を検知する"),
                    )
                })
                .changed()
                {
                    self.apply_hook_setup(&ctx_for_setup, hooks_enabled);
                }
                if !self.hooks_enabled {
                    if icon_text_button(ui, ICON_START, tr("CLI フックを自動設定")).clicked()
                    {
                        self.apply_hook_setup(&ctx_for_setup, true);
                    }
                } else {
                    if secondary_button(ui, tr("再同期")).clicked() {
                        self.apply_hook_setup(&ctx_for_setup, true);
                    }
                    if secondary_button(ui, tr("すべて解除")).clicked() {
                        self.apply_hook_setup(&ctx_for_setup, false);
                    }
                }
            });
            ui.add_space(SPACE_XS);
            let previous_auto_approve_workspace_prompts = self.store.auto_approve_workspace_prompts;
            ui.horizontal(|ui| {
                if choice_mark(ui, palette, |ui| {
                    ui.checkbox(
                        &mut self.store.auto_approve_workspace_prompts,
                        tr("初回起動時のフォルダ信頼プロンプトを自動承認する"),
                    )
                })
                .changed()
                    && !self.persist()
                {
                    self.store.auto_approve_workspace_prompts =
                        previous_auto_approve_workspace_prompts;
                }
                ui.label(
                    RichText::new(tr("フォルダ信頼のみ"))
                        .size(12.0)
                        .color(palette.text_muted),
                );
            });
        });
        ui.add_space(SPACE_MD);
        let mut prefs_changed = false;
        wide_card(ui, palette, |ui| {
            section_title(ui, palette, tr("worktree・ブランチ連動"));
            prefs_changed |= choice_mark(ui, palette, |ui| {
                ui.checkbox(
                    &mut self.hook_settings.inherit_tab_folder,
                    tr("新しいタブをプロジェクト直下ではなく現在のセッションのフォルダで開く"),
                )
            })
            .changed();
            if choice_mark(ui, palette, |ui| {
                ui.checkbox(
                    &mut self.hook_settings.auto_rename_tab_on_worktree,
                    tr("worktree・ブランチの作成時にタブ名を自動で変更する"),
                )
            })
            .changed()
            {
                prefs_changed = true;
            }
            ui.label(
                RichText::new(tr(
                    "手動で変更したタブ名や既定ブランチ（main 等）は上書きしません。",
                ))
                .small()
                .color(palette.text_muted),
            );
            ui.add_enabled_ui(self.hook_settings.auto_rename_tab_on_worktree, |ui| {
                if choice_mark(ui, palette, |ui| {
                    ui.checkbox(
                        &mut self.hook_settings.shorten_branch_tab_name,
                        tr("ブランチの接頭辞（feature/・fix/ 等）を省略して短く表示する"),
                    )
                })
                .changed()
                {
                    prefs_changed = true;
                }
            });
            if choice_mark(ui, palette, |ui| {
                ui.checkbox(
                    &mut self.hook_settings.auto_sync_worktree_path,
                    tr("worktree の作成・移動に合わせて「変更」「ファイル」の作業パスも同期する"),
                )
            })
            .changed()
            {
                prefs_changed = true;
            }
        });
        ui.add_space(SPACE_MD);
        let mut mode_changed = false;
        wide_card(ui, palette, |ui| {
            section_title(ui, palette, tr("StatusLine の設定"));
            for (mode, label) in [
                (
                    StatusLineMode::TelemetrySilent,
                    tr("自動（既存を保持し、空き枠のみ使用量を取得）"),
                ),
                (
                    StatusLineMode::OperonDisplay,
                    tr("Operon 標準の StatusLine を表示"),
                ),
                (
                    StatusLineMode::WrapExisting,
                    tr("既存の StatusLine を維持して Operon と併用（ラップ）"),
                ),
                (StatusLineMode::Off, tr("StatusLine を使わない")),
            ] {
                if choice_mark(ui, palette, |ui| {
                    ui.radio_value(&mut self.hook_settings.statusline_mode, mode, label)
                })
                .changed()
                {
                    mode_changed = true;
                }
            }
            if tools.codex {
                ui.add_space(SPACE_XS);
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        RichText::new(tr("Codex CLI は組み込み TUI ステータス行を使用します。"))
                            .small()
                            .color(palette.text_muted),
                    );
                    if secondary_button(ui, tr("Codex おすすめ status_line を適用")).clicked()
                    {
                        self.request_codex_tui_statusline_apply();
                    }
                });
            }
        });
        if prefs_changed || mode_changed {
            self.save_hook_preferences();
        }
        if mode_changed && self.hooks_enabled {
            self.request_hook_apply(true);
        }
    }
}
