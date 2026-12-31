use crate::*;

impl OperonApp {
    /// Past CLI conversations, found and restored. It lived under the launch
    /// form and moved to 履歴 (change 092): starting a session and importing
    /// an old one are two jobs.
    pub(crate) fn ui_history_cli_section(&mut self, ui: &mut egui::Ui) {
        let project_id = self
            .history_project
            .or(self.selected_project)
            .filter(|id| folder_projects(&self.store.projects).any(|project| project.id == *id))
            .or_else(|| {
                folder_projects(&self.store.projects)
                    .next()
                    .map(|project| project.id)
            });
        let Some(project) = project_id
            .and_then(|id| self.store.projects.iter().find(|project| project.id == id))
            .cloned()
        else {
            return;
        };
        let projects: Vec<(Uuid, String)> = folder_projects(&self.store.projects)
            .map(|project| (project.id, project.name.clone()))
            .collect();
        fold(tr("CLI セッション（過去の会話の検出と復元）"))
            .id_salt("history-cli")
            .default_open(false)
            .show(ui, |ui| {
                let find = ui.horizontal_wrapped(|ui| {
                    ui.label(tr("プロジェクト"));
                    choice_box("history-project")
                        .selected_text(&project.name)
                        .truncate()
                        .show_ui(ui, |ui| {
                            for (id, name) in &projects {
                                if ui.selectable_label(*id == project.id, name).clicked()
                                    && *id != project.id
                                {
                                    self.history_project = Some(*id);
                                    // A note is written for one project's
                                    // conversation; it does not follow.
                                    self.handoff_note_input.clear();
                                }
                            }
                        });
                    let find = tr("ローカル CLI セッションを検出");
                    let room = button_width(ui, &format!("{ICON_SEARCH}  {find}"));
                    keep_together(ui, room);
                    icon_text_button(ui, ICON_SEARCH, find)
                        .on_hover_text(tr("このプロジェクトのフォルダで会話を探す"))
                        .clicked()
                });
                let find = find.inner;
                if find {
                    self.scan_cli_sessions(&project);
                }
                self.ui_cli_sessions(ui, &project);
            });
        ui.separator();
    }

    pub(crate) fn ui_cli_sessions(&mut self, ui: &mut egui::Ui, project: &Project) {
        let palette = self.store.theme.palette();
        let remembered_count = self
            .store
            .native_session_references
            .iter()
            .filter(|reference| reference.project_id == project.id)
            .count();
        let recent_handoffs = self
            .store
            .cli_handoffs
            .iter()
            .filter(|handoff| handoff.project_id == project.id)
            .rev()
            .take(3)
            .cloned()
            .collect::<Vec<_>>();
        if remembered_count > 0 && !self.cli_sessions.contains_key(&project.id) {
            ui.label(
                RichText::new(tf!("ローカル参照 {remembered_count} 件を保存済み。更新すると最新の履歴が優先されます。", remembered_count = remembered_count))
                .small()
                .weak(),
            );
        }
        for handoff in recent_handoffs {
            ui.label(
                RichText::new(format!(
                    "{ICON_RESTORE} {}: {} → {} · {}",
                    if handoff.full_history {
                        tr("会話全履歴を復元")
                    } else {
                        tr("Handoff バンドルで引き継ぎ")
                    },
                    handoff.source_provider.label(),
                    agent_choice_copy(&handoff.target_agent).0,
                    relative_time(handoff.created_at)
                ))
                .size(12.0)
                .color(palette.text_muted),
            );
        }
        if let Some(cli_sessions) = self.cli_sessions.get(&project.id).cloned() {
            if cli_sessions.is_empty() {
                ui.label(
                    RichText::new(tr(
                        "このプロジェクトのローカル CLI セッションは見つかりませんでした。",
                    ))
                    .weak(),
                );
            }
            if !cli_sessions.is_empty() {
                ui.label(
                    RichText::new(tf!(
                        "{ICON_RESUME} 元の CLI で再開 · {ICON_RESTORE} コンパクトな Handoff バンドルで別 CLI または新しいセッションへ引き継ぎ",
                        ICON_RESTORE = ICON_RESTORE,
                        ICON_RESUME = ICON_RESUME
                    ))
                    .size(12.0)
                    .color(palette.text),
                );
                if self.tools.grok {
                    ui.label(
                        RichText::new(tr(
                            "Grok Build は会話の応答をローカルの履歴ファイルに保存しないため、ナレッジ収集・他 CLI への引き継ぎには対応していません。",
                        ))
                        .size(11.5)
                        .color(palette.text_muted),
                    );
                }
                ui.add(
                    egui::TextEdit::multiline(&mut self.handoff_note_input)
                        .hint_text(tr("Handoff メモ（任意）"))
                        .desired_rows(2)
                        .desired_width(f32::INFINITY),
                );
            }
            let found = cli_sessions.len();
            for cli_session in cli_sessions.into_iter().take(CLI_SESSIONS_SHOWN) {
                wide_card(ui, palette, |ui| {
                    let (resume, show_file) = title_row(
                        ui,
                        |ui| {
                            let resume = is_safe_cli_session_id(&cli_session.id)
                                && icon_button(ui, palette, ICON_RESUME, tr("元の CLI で再開"))
                                    .clicked();
                            let show_file =
                                icon_button(ui, palette, ICON_FOLDER_OPEN, tr("Finder で表示"))
                                    .clicked();
                            ui.label(
                                RichText::new(relative_time(cli_session.updated_at))
                                    .small()
                                    .weak(),
                            );
                            (resume, show_file)
                        },
                        |ui| {
                            ui.label(RichText::new(cli_session.provider.label()).small().weak());
                            ui.add(
                                egui::Label::new(
                                    RichText::new(
                                        cli_session.title.as_deref().unwrap_or(&cli_session.id),
                                    )
                                    .strong(),
                                )
                                .truncate(),
                            );
                        },
                    );
                    if show_file {
                        let path = cli_session.path.clone();
                        self.request_system_action(tr("Finder で表示"), move || {
                            reveal_path(&path)
                        });
                    }
                    if resume {
                        self.resume_cli_session(project, &cli_session);
                    }
                    // The ID the CLI itself resumes with. A titled card used to
                    // hide it, which left the two conversations a person is
                    // choosing between looking identical — and it is the ID
                    // that the restore names back to them.
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = SPACE_XS;
                        ui.label(
                            RichText::new(tf!(
                                "現在の {p0} セッション ID",
                                p0 = cli_session.provider.label()
                            ))
                            .size(11.5)
                            .color(palette.text_faint),
                        );
                        let copy = CONTROL_HEIGHT_SMALL + ui.spacing().item_spacing.x;
                        capped_label(
                            ui,
                            ui.available_width() - copy,
                            RichText::new(&cli_session.id)
                                .size(11.5)
                                .monospace()
                                .color(palette.text_faint),
                        );
                        resume_copy_button(ui, palette, cli_session.provider, &cli_session.id);
                    });
                    if let Some(branch) = &cli_session.branch {
                        ui.label(
                            RichText::new(format!("{ICON_BRANCH} {branch}"))
                                .size(12.5)
                                .color(palette.branch),
                        );
                    }
                    if let Some(message) = &cli_session.last_user_message {
                        ui.label(
                            RichText::new(tr("この会話の最後の依頼"))
                                .size(11.5)
                                .color(palette.text_faint),
                        );
                        ui.label(
                            RichText::new(truncate_chars(message, 160))
                                .size(12.5)
                                .color(palette.text),
                        );
                    }
                    if cli_session.provider == CliProvider::Grok {
                        ui.label(
                            RichText::new(tr(
                                "Grok Build は元の CLI で再開のみ対応しています（会話の応答をローカルに保存しないため、Handoff・ナレッジ収集には非対応）。",
                            ))
                            .size(12.0)
                            .color(palette.text_muted),
                        );
                    } else {
                        let target = ui.horizontal_wrapped(|ui| {
                            ui.label(
                                RichText::new(tr("復元先"))
                                    .size(12.0)
                                    .color(palette.text_muted),
                            );
                            // Every card offers its own picker: the listed sessions
                            // can come from different CLIs, and one shared choice
                            // would keep flipping as their cards render.
                            let mut target = self
                                .handoff_target_inputs
                                .get(&cli_session.id)
                                .cloned()
                                .unwrap_or_else(|| {
                                    default_handoff_target(cli_session.provider, &self.tools)
                                        .to_owned()
                                });
                            choice_box(("handoff-target", &cli_session.id))
                                .selected_text(restore_target_label(&target, cli_session.provider))
                                .truncate()
                                .show_ui(ui, |ui| {
                                    // The CLI this conversation already lives in is
                                    // on the list too: restoring there forks it into
                                    // a second conversation of that CLI's own, which
                                    // is how a person keeps a branch of the work
                                    // without abandoning the one they are in.
                                    for agent in FULL_HISTORY_RESTORE_TARGETS.iter().copied() {
                                        ui.selectable_value(
                                            &mut target,
                                            agent.to_owned(),
                                            restore_target_label(agent, cli_session.provider),
                                        );
                                    }
                                });
                            // The picker beside it already names the destination, so
                            // the button says what happens rather than repeating it.
                            let hand_over = tr("Handoff バンドルで引き継ぐ");
                            let room = button_width(ui, &format!("{ICON_RESTORE}  {hand_over}"));
                            keep_together(ui, room);
                            if is_safe_cli_session_id(&cli_session.id)
                                && icon_text_button(ui, ICON_RESTORE, hand_over)
                                    .on_hover_text(if target == cli_session.provider.agent() {
                                        tf!(
                                            "同じ {p0} にコンパクトな Handoff バンドルで新しい会話を開始します",
                                            p0 = cli_session.provider.label()
                                        )
                                    } else {
                                        tf!(
                                            "{p0} へコンパクトな Handoff バンドルで引き継ぎます",
                                            p0 = agent_choice_copy(&target).0
                                        )
                                    })
                                    .clicked()
                            {
                                self.handoff_cli_session(project, &cli_session, &target);
                            }
                            target
                        })
                        .inner;
                        self.ui_handoff_launch_options(ui, palette, &cli_session.id, &target);
                        self.handoff_target_inputs
                            .insert(cli_session.id.clone(), target);
                    }
                });
                ui.add_space(SPACE_XS);
            }
            if found > CLI_SESSIONS_SHOWN {
                ui.label(
                    RichText::new(tf!(
                        "{total} 件のうち新しい {shown} 件を表示しています。",
                        total = found,
                        shown = CLI_SESSIONS_SHOWN
                    ))
                    .small()
                    .weak(),
                );
            }
        } else {
            ui.label(
                RichText::new(tr(
                    "Operon の外で起動したネイティブセッションを検出します。",
                ))
                .weak(),
            );
        }
    }
}
