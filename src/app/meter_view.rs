//! Live per-session runtime meter and 7-day cross-agent efficiency card
//! (change 333).
//!
//! Kept beside `src/app/ports_view.rs` so `src/app.rs` and `src/app/screens.rs`
//! stay within the module-size band. All disk reads happen on the background
//! worker via `refresh_meter_snapshot`; nothing drawn here touches the
//! filesystem.

use crate::*;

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
            .last_meter_poll
            .is_some_and(|last| now.saturating_duration_since(last) < interval)
        {
            return;
        }
        self.last_meter_poll = Some(now);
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
                    .worktree_path
                    .clone()
                    .or_else(|| {
                        self.store
                            .projects
                            .iter()
                            .find(|p| p.id == session.project_id)
                            .map(|p| p.path.clone())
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
        self.spawn_background(BackgroundKey::MeterRefresh, move || {
            BackgroundResult::MeterRefreshed(refresh_meter_snapshot(&targets))
        });
    }

    /// Compact runtime meter in a session pane's header: context fullness,
    /// prompt cache hit rate, and estimated cost. Drawn quietly when data
    /// exists; omitted otherwise.
    pub(crate) fn ui_session_meter(&self, ui: &mut egui::Ui, palette: &Palette, session: &Session) {
        let Some(meter) = self.meter.by_session.get(&session.id) else {
            return;
        };
        let label = meter.compact_label();
        if label.is_empty() {
            return;
        }
        meta_separator(ui, palette);
        let ink = if meter.is_context_high() {
            palette.warning
        } else {
            palette.text_muted
        };
        let response = ui.label(RichText::new(label).size(11.5).color(ink));
        response.on_hover_text(session_meter_tooltip(meter));
    }

    /// Compact 7-day local efficiency comparison across Freehand, Codex CLI,
    /// and Claude Code on the Home screen. Drawn only when local logs hold
    /// activity in the window.
    pub(crate) fn ui_home_efficiency_summary(&self, ui: &mut egui::Ui, palette: &Palette) {
        if self.meter.summary.rows.is_empty() {
            return;
        }
        ui.add_space(SPACE_MD);
        card_frame(palette).show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(tf!(
                        "直近 {days} 日間のエージェント効率",
                        days = self.meter.summary.window_days
                    ))
                    .size(13.5)
                    .strong()
                    .color(palette.text_strong),
                );
                ui.label(
                    RichText::new(tr("ローカルログ集計（API 単価換算）"))
                        .size(11.5)
                        .color(palette.text_muted),
                );
            });
            ui.add_space(SPACE_XS);
            for row in &self.meter.summary.rows {
                ui.horizontal(|ui| {
                    agent_icon(ui, row.provider.agent(), 16.0);
                    ui.label(
                        RichText::new(row.provider.label())
                            .size(12.5)
                            .strong()
                            .color(palette.text),
                    );
                    meta_separator(ui, palette);
                    ui.label(
                        RichText::new(tf!("{n} セッション", n = row.sessions))
                            .size(12.0)
                            .color(palette.text_muted),
                    );
                    meta_separator(ui, palette);
                    ui.label(
                        RichText::new(tf!(
                            "入力 {tokens}",
                            tokens = format_compact_tokens(row.input_tokens)
                        ))
                        .size(12.0)
                        .color(palette.text_muted),
                    );
                    if let Some(cache) = row.cache_hit_percent() {
                        meta_separator(ui, palette);
                        let cache_color = if cache >= 75 {
                            palette.success
                        } else {
                            palette.text_muted
                        };
                        ui.label(
                            RichText::new(tf!("キャッシュ {pct}%", pct = cache))
                                .size(12.0)
                                .color(cache_color),
                        );
                    }
                    if row.context_edits > 0 {
                        meta_separator(ui, palette);
                        ui.label(
                            RichText::new(tf!("自律整理 {n} 回", n = row.context_edits))
                                .size(12.0)
                                .color(palette.info),
                        );
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let cost_label = if row.unpriced_tokens > 0 && row.cost_usd == 0.0 {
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
                        ui.label(
                            RichText::new(cost_label)
                                .size(12.0)
                                .strong()
                                .color(palette.text_strong),
                        );
                    });
                });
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
            "推定コスト (API 単価): {cost}",
            cost = format_usd(cost)
        ));
    }
    if meter.context_edits > 0 {
        lines.push(tf!(
            "モデルによるコンテキスト整理: {n} 回",
            n = meter.context_edits
        ));
    }
    lines.join("\n")
}
