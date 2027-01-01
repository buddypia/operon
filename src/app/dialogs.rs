//! The dialogs that only ask or only wait: the restore and launch cards, and
//! what is asked before a merge, a pull request and a run script (change 430).
//! A sheet with a form of its own is beside what it fills in: `broadcast`,
//! `idle_stop`, `folder_picker`, `pathless_project`, `project_appearance`,
//! `ports_view`, and the launch sheet and the palette in `screens`. Every one
//! of them is drawn with `src/ui/dialog.rs`.

use crate::*;

/// What the pull request sheet holds until GitHub has taken it.
#[derive(Debug, Clone)]
pub(crate) struct PullRequestDraft {
    pub(crate) project: Uuid,
    pub(crate) worktree: PathBuf,
    pub(crate) title: String,
    pub(crate) body: String,
    pub(crate) draft: bool,
    /// Why the last press did nothing. The sheet stays with what was typed.
    pub(crate) error: Option<String>,
}

impl OperonApp {
    /// Whether a dialog that holds typed text, or a question, is open. No
    /// shortcut and no notification changes the page under one: it would throw
    /// the text away, or answer for something else.
    pub(crate) fn dialog_holds_answer(&self) -> bool {
        self.launch_sheet_open
            || self.broadcast_sheet.is_some()
            || self.idle_stop_sheet.is_some()
            || self.folder_picker.is_some()
            || self.pathless_project_sheet.is_some()
            || self.appearance.picker.is_some()
            || self.pending_land_worktree.is_some()
            || self.pending_pull_request.is_some()
            || self.pr_feedback_modal.is_some()
            || self.pending_run_script.is_some()
            || self.pending_port_stop.is_some()
            || self.pending_session_stop.is_some()
            || self.knowledge.promotion_draft.is_some()
    }

    pub(crate) fn dialog_is_open(&self) -> bool {
        self.dialog_holds_answer()
            || self.command_palette_open
            || self.restore_progress.is_some()
            || self.launch_failed()
    }

    /// Whether a launch that did not start is on screen, waiting to be read.
    pub(crate) fn launch_failed(&self) -> bool {
        self.launch_progress
            .as_ref()
            .is_some_and(|progress| progress.failure.is_some())
    }

    /// Every dialog that is open, over the page. Which of them is in front, and
    /// takes the keys, is the one that opened last (`dialog_in_front`).
    ///
    /// A dialog takes the keyboard from the window behind it, so the terminal
    /// or field that had it when the first one opened gets it back once the
    /// last one is gone.
    pub(crate) fn ui_dialogs(&mut self, ctx: &egui::Context, palette: &Palette) {
        let keyboard = ctx.memory(|memory| memory.focused());
        // The usage card holds no keyboard and would lie over the veil.
        if self.dialog_is_open() {
            self.usage_popover_open = false;
        }
        self.ui_command_palette(ctx);
        self.ui_launch_sheet(ctx);
        self.ui_folder_picker(ctx);
        self.ui_pathless_project_sheet(ctx);
        self.ui_broadcast_sheet(ctx);
        self.ui_idle_stop_sheet(ctx);
        self.ui_appearance_picker(ctx);
        self.ui_restore_modal(ctx);
        self.ui_launch_modal(ctx);
        self.ui_land_worktree_modal(ctx, palette);
        self.ui_create_pr_modal(ctx, palette);
        self.ui_pr_feedback_modal(ctx, palette);
        self.ui_run_script_modal(ctx, palette);
        self.ui_port_stop_modal(ctx, palette);
        self.ui_session_stop_modal(ctx, palette);
        self.ui_knowledge_promote_modal(ctx, palette);
        if self.dialog_is_open() {
            self.keyboard_before_dialog.get_or_insert(keyboard);
        } else if let Some(before) = self.keyboard_before_dialog {
            // egui holds the keyboard for a dialog one pass longer than the
            // dialog is drawn, and would take it back at once.
            if ctx.memory(|memory| memory.top_modal_layer().is_some()) {
                ctx.request_repaint();
                return;
            }
            self.keyboard_before_dialog = None;
            if let Some(id) = before {
                if self.terminal_focus_request.is_none() {
                    ctx.memory_mut(|memory| {
                        if memory.focused().is_none() {
                            memory.request_focus(id);
                        }
                    });
                }
            }
        }
    }

    /// The restore window: the only job in this app a person waits on.
    ///
    /// Every other background task finishes inside a frame or two and reports
    /// into the notice banner. A full-history restore does not — it reads a
    /// whole conversation and writes it back out in another CLI's format — and
    /// a one-line banner asking somebody to wait is a line they will scroll
    /// past. So this takes the window the way ⌘K does, and answers the three
    /// things people ask of a restore: which conversation is being read, where
    /// it is going, and whether it is costing anything.
    ///
    /// Dismissing it closes the window and nothing else. The import is a
    /// background thread either way, and its result still arrives in the
    /// banner — so the button says that rather than pretending to cancel.
    pub(crate) fn ui_restore_modal(&mut self, ctx: &egui::Context) {
        let Some(progress) = self.restore_progress.clone() else {
            return;
        };
        let palette = self.store.theme.palette();
        let mut dismissed = dialog_escape(ctx, "restore-modal");
        dialog(ctx, palette, "restore-modal", DIALOG_WIDTH, |ui| {
            dialog_title(
                ui,
                palette,
                DialogMark::Working,
                &restore_progress_title(&progress),
                |_| {},
            );
            ui.add_space(SPACE_SM);
            // The conversation by name, because a project can hold several that
            // opened with the same request and the ID is the only thing that
            // tells them apart.
            plumbing_row(
                ui,
                palette,
                tr("復元元の会話 ID"),
                &progress.source_conversation,
            );
            plumbing_row(ui, palette, tr("復元先"), progress.destination.label());
            ui.add_space(SPACE_SM);
            dialog_quote(
                ui,
                palette,
                tr("復元元の最後の依頼"),
                &progress.last_user_message,
            );
            dialog_rule(ui, palette);
            // Two rows, not one: the sentence and the button used to share a
            // horizontal layout and overlapped at this width.
            // `restore_progress_footer` owns that geometry and is the only
            // place it is written.
            let (_status, action) =
                restore_progress_footer(ui, palette, progress.started_at.elapsed().as_secs());
            dismissed |= action
                .on_hover_text(tr("この表示だけ閉じます。復元は続き、結果は通知に出ます。"))
                .clicked();
        });
        if dismissed {
            self.restore_progress = None;
        }
    }

    /// A launch that did not start: what was to run, where, and why it did not,
    /// with another try. One that is starting is shown by the terminal it
    /// opened, and nothing covers that.
    pub(crate) fn ui_launch_modal(&mut self, ctx: &egui::Context) {
        let Some(progress) = self.launch_progress.clone() else {
            return;
        };
        let Some(error) = &progress.failure else {
            return;
        };
        let palette = self.store.theme.palette();
        let mut close = dialog_escape(ctx, "launch-modal");
        let mut retry = false;
        let mut open_settings = false;
        dialog(ctx, palette, "launch-modal", DIALOG_WIDTH, |ui| {
            let title = tr("セッションの起動に失敗しました");
            close |= dialog_title(ui, palette, DialogMark::Failed, title, |_| {});
            ui.add_space(SPACE_SM);
            plumbing_row(
                ui,
                palette,
                tr("作業フォルダ"),
                &friendly_path(&progress.worktree_path),
            );
            if !progress.project_name.is_empty() {
                plumbing_row(ui, palette, tr("プロジェクト"), &progress.project_name);
            }
            if progress.agent != "terminal" {
                let agent = agent_choice_copy(&progress.agent).0;
                plumbing_row(ui, palette, tr("エージェント"), agent);
            }
            if !progress.agent_command.is_empty() {
                plumbing_row(ui, palette, tr("起動コマンド"), &progress.agent_command);
            }
            if !progress.goal.trim().is_empty() {
                ui.add_space(SPACE_SM);
                dialog_quote(ui, palette, tr("依頼内容"), &progress.goal);
            }
            ui.add_space(SPACE_SM);
            banner(ui, palette, ICON_ATTENTION, palette.danger, error);
            dialog_rule(ui, palette);
            let missing_tool = error.contains("tmux") || error.contains("PATH");
            let (settings, (again, closed)) = dialog_buttons(
                ui,
                |ui| missing_tool && quiet_button(ui, palette, tr("設定を開く")).clicked(),
                |ui| {
                    (
                        primary_button(ui, palette, ICON_START, tr("再試行")).clicked(),
                        secondary_button(ui, tr("閉じる")).clicked(),
                    )
                },
            );
            open_settings = settings;
            retry = again;
            close |= closed;
        });
        if retry {
            self.launch_progress = None;
            self.start_session(progress.session_id);
        } else if open_settings {
            self.launch_progress = None;
            self.open_settings(SettingsSection::Agents);
        } else if close {
            self.launch_progress = None;
        }
    }

    /// Asked before a worktree's branch is merged into the mainline. The answer
    /// closes it, and what became of the merge is a notice.
    pub(crate) fn ui_land_worktree_modal(&mut self, ctx: &egui::Context, palette: &Palette) {
        let Some((project_id, worktree, branch)) = self.pending_land_worktree.clone() else {
            return;
        };
        let project = self
            .store
            .projects
            .iter()
            .find(|project| project.id == project_id)
            .cloned();
        let Some(project) = project else {
            self.pending_land_worktree = None;
            return;
        };
        let base = self.cached_land_worktree_base(&project);
        let mut close = dialog_escape(ctx, "land-worktree");
        let mut land = false;
        dialog(ctx, palette, "land-worktree", DIALOG_WIDTH, |ui| {
            let title = tr("worktree をメインラインにマージ");
            close |= dialog_title(ui, palette, DialogMark::Plain, title, |_| {});
            ui.add_space(SPACE_SM);
            ui.label(tr("現在の worktree の変更をメインラインにマージします。"));
            ui.add_space(SPACE_SM);
            plumbing_row(ui, palette, tr("マージ元"), &branch);
            plumbing_row(ui, palette, tr("マージ先"), &base);
            ui.add_space(SPACE_SM);
            choice_mark(ui, palette, |ui| {
                ui.checkbox(
                    &mut self.land_auto_cleanup,
                    tr("マージ成功後に worktree とブランチを自動で削除する"),
                )
            });
            dialog_rule(ui, palette);
            let (_, (pressed, cancelled)) = dialog_buttons(
                ui,
                |_| {},
                |ui| {
                    (
                        primary_button(ui, palette, ICON_BRANCH, tr("マージを実行")).clicked(),
                        secondary_button(ui, tr("キャンセル")).clicked(),
                    )
                },
            );
            land = pressed;
            close |= cancelled;
        });
        if land || close {
            self.pending_land_worktree = None;
            self.cached_land_base = None;
        }
        if land {
            self.land_worktree(&project, &worktree, &branch, self.land_auto_cleanup);
        }
    }

    /// Opens the pull request sheet for the branch checked out in `worktree`.
    /// `branch` gives its title a start.
    pub(crate) fn open_pull_request_sheet(
        &mut self,
        project: Uuid,
        worktree: PathBuf,
        branch: Option<&str>,
    ) {
        let title = branch
            .map(|branch| branch.strip_prefix("origin/").unwrap_or(branch))
            .map(|branch| format!("feat: changes from {branch}"))
            .unwrap_or_default();
        self.pending_pull_request = Some(PullRequestDraft {
            project,
            worktree,
            title,
            body: String::new(),
            draft: false,
            error: None,
        });
    }

    pub(crate) fn ui_create_pr_modal(&mut self, ctx: &egui::Context, palette: &Palette) {
        let Some(mut sheet) = self.pending_pull_request.take() else {
            return;
        };
        let project = self
            .store
            .projects
            .iter()
            .find(|project| project.id == sheet.project)
            .cloned();
        let Some(project) = project else {
            return;
        };
        let creating = self
            .background_tasks
            .contains(&BackgroundKey::CreatePullRequest(sheet.worktree.clone()));
        let mut close = dialog_escape(ctx, "create-pull-request");
        let mut insert_diff = false;
        let mut create = false;
        dialog(ctx, palette, "create-pull-request", DIALOG_WIDTH, |ui| {
            let title = tr("PR を作成");
            close |= dialog_title(ui, palette, DialogMark::Plain, title, |_| {});
            ui.add_space(SPACE_SM);
            ui.label(tr("タイトル"));
            ui.add(egui::TextEdit::singleline(&mut sheet.title).desired_width(f32::INFINITY));
            ui.add_space(SPACE_XS);
            ui.label(tr("説明"));
            // A long diff scrolls here instead of pushing the buttons out of
            // the window.
            dialog_body(ui, f32::INFINITY, |ui| {
                ui.add(
                    egui::TextEdit::multiline(&mut sheet.body)
                        .desired_rows(6)
                        .desired_width(f32::INFINITY),
                );
            });
            ui.add_space(SPACE_XS);
            choice_mark(ui, palette, |ui| {
                ui.checkbox(&mut sheet.draft, tr("下書きとして作成"))
            });
            if creating {
                ui.label(RichText::new(tr("PR を作成しています…")).color(palette.text_muted));
            } else if let Some(error) = &sheet.error {
                ui.add_space(SPACE_XS);
                banner(ui, palette, ICON_ATTENTION, palette.danger, error);
            }
            dialog_rule(ui, palette);
            let ready = !creating && !sheet.title.trim().is_empty();
            let (inserted, (pressed, cancelled)) = dialog_buttons(
                ui,
                |ui| quiet_button(ui, palette, tr("差分を説明に入れる")).clicked(),
                |ui| {
                    let label = tr("PR を作成");
                    let create = ui
                        .add_enabled_ui(ready, |ui| {
                            primary_button(ui, palette, ICON_BRANCH, label).clicked()
                        })
                        .inner;
                    // Closing the sheet does not take back what GitHub was
                    // already asked for.
                    let leave = if creating {
                        tr("閉じる")
                    } else {
                        tr("キャンセル")
                    };
                    (create, secondary_button(ui, leave).clicked())
                },
            );
            insert_diff = inserted;
            create = pressed;
            close |= cancelled;
        });
        if close {
            return;
        }
        if insert_diff {
            sheet.error = match git_branch_diff(&sheet.worktree) {
                Ok(diff) if diff.trim().is_empty() => {
                    Some(tr("メインラインとの差分はありません。").into())
                }
                Ok(diff) => {
                    if !sheet.body.trim().is_empty() {
                        sheet.body.push_str("\n\n");
                    }
                    sheet.body.push_str(&tf!(
                        "## 概要\n\n変更内容:\n\n{diff_summary}",
                        diff_summary = truncate_chars(&diff, 500)
                    ));
                    None
                }
                Err(error) => Some(tf!("差分を取得できません: {error}", error = error)),
            };
        }
        if create {
            sheet.error = None;
            self.create_pull_request(
                &project,
                &sheet.worktree,
                &sheet.title,
                &sheet.body,
                sheet.draft,
            );
        }
        self.pending_pull_request = Some(sheet);
    }

    /// Review and confirm writing a Knowledge entry to `AGENTS.md` (optionally
    /// linked from `CLAUDE.md` via `@AGENTS.md`) or `.operon/prompts/<slug>.md`.
    pub(crate) fn ui_knowledge_promote_modal(&mut self, ctx: &egui::Context, palette: &Palette) {
        let Some(mut draft) = self.knowledge.promotion_draft.take() else {
            return;
        };
        let promoting = self
            .background_tasks
            .contains(&BackgroundKey::KnowledgePromote(draft.project_id));
        let mut close = dialog_escape(ctx, "knowledge-promote");
        let mut apply = false;
        let mut reset_text = false;
        dialog(ctx, palette, "knowledge-promote", DIALOG_WIDTH, |ui| {
            close |= dialog_title(
                ui,
                palette,
                DialogMark::Plain,
                tr("ルール・テンプレートに反映"),
                |_| {},
            );
            ui.add_space(SPACE_SM);
            let previous_target = draft.target;
            ui.horizontal_wrapped(|ui| {
                choice_mark(ui, palette, |ui| {
                    ui.radio_value(
                        &mut draft.target,
                        PromotionTarget::AgentsMd,
                        PromotionTarget::AgentsMd.label(),
                    )
                });
                choice_mark(ui, palette, |ui| {
                    ui.radio_value(
                        &mut draft.target,
                        PromotionTarget::PromptTemplate,
                        PromotionTarget::PromptTemplate.label(),
                    )
                });
            });
            if draft.target != previous_target {
                draft.error = None;
                if !draft.text_edited {
                    draft.text = default_promotion_draft_from(
                        &draft.entry_title,
                        &draft.entry_body,
                        draft.target,
                    );
                }
            }
            let trimmed_slug = draft.slug.trim().to_owned();
            let destination = match draft.target {
                PromotionTarget::AgentsMd if draft.link_claude_md => {
                    format!(
                        "{AGENTS_MD_FILENAME} › {AGENTS_MD_LEARNED_HEADING} + {CLAUDE_MD_FILENAME} ({CLAUDE_MD_AGENTS_INCLUDE})"
                    )
                }
                PromotionTarget::AgentsMd => {
                    format!("{AGENTS_MD_FILENAME} › {AGENTS_MD_LEARNED_HEADING}")
                }
                PromotionTarget::PromptTemplate => {
                    format!("{PROMPT_TEMPLATES_RELATIVE_DIR}/{trimmed_slug}.md")
                }
            };
            plumbing_row(ui, palette, tr("反映先"), &destination);
            ui.add_space(SPACE_XS);
            let mut slug_error: Option<String> = None;
            if draft.target == PromotionTarget::PromptTemplate {
                ui.horizontal_wrapped(|ui| {
                    ui.label(tr("ファイル名:"));
                    ui.add(egui::TextEdit::singleline(&mut draft.slug).desired_width(220.0));
                    ui.label(".md");
                });
                let slug = draft.slug.trim();
                if !is_safe_prompt_slug(slug) {
                    slug_error = Some(
                        tr("テンプレート名には半角英小文字・数字・ハイフン・アンダースコアのみ使えます。")
                            .to_owned(),
                    );
                } else {
                    let path = prompt_template_file_path(&draft.project_path, slug);
                    if path.exists() || fs::symlink_metadata(&path).is_ok() {
                        slug_error = Some(tf!(
                            ".operon/prompts/{slug}.md はすでに存在します。別の名前にしてください。",
                            slug = slug
                        ));
                    }
                }
                if let Some(error) = &slug_error {
                    ui.label(RichText::new(error).size(12.0).color(palette.danger));
                }
            } else {
                if let Some(lines) = draft
                    .agents_md_lines
                    .filter(|lines| *lines > AGENTS_MD_BLOAT_WARN_LINES)
                {
                    ui.label(
                        RichText::new(tf!(
                            "AGENTS.md は現在 {lines} 行あります。肥大化を防ぐため .operon/prompts/ への分離も検討してください。",
                            lines = lines
                        ))
                        .size(12.0)
                        .color(palette.warning),
                    );
                }
                match draft.claude_md_link {
                    ClaudeMdLinkStatus::MissingLink => {
                        choice_mark(ui, palette, |ui| {
                            ui.checkbox(
                                &mut draft.link_claude_md,
                                tr("CLAUDE.md に @AGENTS.md を追記する（Claude Code でも読み込む）"),
                            )
                        });
                    }
                    ClaudeMdLinkStatus::NoClaudeMd => {
                        choice_mark(ui, palette, |ui| {
                            ui.checkbox(
                                &mut draft.link_claude_md,
                                tr("CLAUDE.md を作成して @AGENTS.md で連結する（Claude Code でも読み込む）"),
                            )
                        });
                    }
                    ClaudeMdLinkStatus::AlreadyLinked => {
                        ui.label(
                            RichText::new(tr("CLAUDE.md はすでに AGENTS.md と連携しています。"))
                                .size(12.0)
                                .color(palette.text_muted),
                        );
                    }
                }
            }
            ui.add_space(SPACE_XS);
            dialog_body(ui, f32::INFINITY, |ui| {
                let response = ui.add(
                    egui::TextEdit::multiline(&mut draft.text)
                        .desired_rows(6)
                        .desired_width(f32::INFINITY),
                );
                if response.changed() {
                    draft.text_edited = true;
                    draft.error = None;
                }
            });
            ui.add_space(SPACE_XS);
            ui.label(
                RichText::new(tr(
                    "リポジトリ内のファイルに書き込まれます。秘密情報や個人パスを含めないでください。",
                ))
                .size(12.0)
                .color(palette.text_muted),
            );
            if promoting {
                ui.label(
                    RichText::new(tr("リポジトリに書き込んでいます…")).color(palette.text_muted),
                );
            } else if let Some(error) = &draft.error {
                ui.add_space(SPACE_XS);
                banner(ui, palette, ICON_ATTENTION, palette.danger, error);
            }
            dialog_rule(ui, palette);
            let ready = !promoting && !draft.text.trim().is_empty() && slug_error.is_none();
            let (reset_clicked, (pressed, cancelled)) = dialog_buttons(
                ui,
                |ui| draft.text_edited && quiet_button(ui, palette, tr("初期案に戻す")).clicked(),
                |ui| {
                    let pressed = ui
                        .add_enabled_ui(ready, |ui| {
                            primary_button(ui, palette, ICON_SAVE, tr("リポジトリに反映")).clicked()
                        })
                        .inner;
                    let leave = if promoting {
                        tr("閉じる")
                    } else {
                        tr("キャンセル")
                    };
                    (pressed, secondary_button(ui, leave).clicked())
                },
            );
            reset_text = reset_clicked;
            apply = pressed;
            close |= cancelled;
        });
        if close {
            return;
        }
        if reset_text {
            draft.text =
                default_promotion_draft_from(&draft.entry_title, &draft.entry_body, draft.target);
            draft.text_edited = false;
            draft.error = None;
        }
        if apply {
            draft.error = None;
            self.promote_knowledge(&draft);
        }
        self.knowledge.promotion_draft = Some(draft);
    }

    /// Asked before `.operon/run.sh` runs, over the first lines of the exact
    /// bytes that would run: a file that changed since is asked about again.
    pub(crate) fn ui_run_script_modal(&mut self, ctx: &egui::Context, palette: &Palette) {
        let Some(pending) = self.pending_run_script.clone() else {
            return;
        };
        let mut close = dialog_escape(ctx, "run-script");
        let mut run = false;
        dialog(ctx, palette, "run-script", DIALOG_WIDTH, |ui| {
            let title = tr("実行スクリプトの確認");
            close |= dialog_title(ui, palette, DialogMark::Plain, title, |_| {});
            ui.add_space(SPACE_SM);
            if pending.changed {
                ui.label(
                    RichText::new(tf!(
                        "{p0} の内容が変わったため実行しませんでした。もう一度確認してください。",
                        p0 = RUN_SCRIPT_RELATIVE_PATH
                    ))
                    .color(palette.warning),
                );
            } else {
                ui.label(tr(".operon/run.sh を実行しようとしています。"));
                ui.label(tr("内容を確認してから承認してください。"));
            }
            ui.add_space(SPACE_SM);
            dialog_body(ui, f32::INFINITY, |ui| {
                script_preview(ui, palette, &pending.script);
            });
            dialog_rule(ui, palette);
            let (_, (pressed, cancelled)) = dialog_buttons(
                ui,
                |_| {},
                |ui| {
                    (
                        primary_button(ui, palette, ICON_START, tr("承認して実行")).clicked(),
                        secondary_button(ui, tr("キャンセル")).clicked(),
                    )
                },
            );
            run = pressed;
            close |= cancelled;
        });
        if !run {
            if close {
                self.pending_run_script = None;
            }
            return;
        }
        self.pending_run_script = None;
        match crate::git::setup::decide_run_script_run(&pending.worktree, &pending.script.digest) {
            crate::git::setup::SetupRunDecision::Run(script) => {
                self.run_approved_script(pending.project, &pending.worktree, &script);
            }
            crate::git::setup::SetupRunDecision::Changed(script) => {
                self.pending_run_script = Some(PendingRunScript {
                    script,
                    changed: true,
                    ..pending
                });
            }
            crate::git::setup::SetupRunDecision::Unreadable => {
                self.notice_failed(tf!(
                    "{p0} を読み直せませんでした。実行していません。",
                    p0 = RUN_SCRIPT_RELATIVE_PATH
                ));
            }
        }
    }

    /// Ask for confirmation before stopping a running session from the UI.
    /// Non-active sessions delegate directly so existing refusal notices stay
    /// intact, and already-pending cancellations retry without re-asking.
    pub(crate) fn request_stop_session(&mut self, session_id: Uuid) {
        let Some(session) = self
            .store
            .sessions
            .iter()
            .find(|session| session.id == session_id)
            .cloned()
        else {
            return;
        };
        if session.status != SessionStatus::Active {
            self.stop_session(session_id);
            return;
        }
        if self
            .background_tasks
            .contains(&BackgroundKey::SessionStop(session_id))
            || ((self.idle_stop_running() || self.auto_idle_stop_running())
                && self.cancellation_pending(session_id))
        {
            return;
        }
        if self.cancellation_pending(session_id) {
            self.stop_session(session_id);
            return;
        }
        self.pending_session_stop = Some(session_id);
    }

    /// Confirmation modal shown before stopping a running session: session
    /// identity, live state, contextual interruption/port/dependency/pin
    /// warnings, and whether the conversation can be resumed from History.
    pub(crate) fn ui_session_stop_modal(&mut self, ctx: &egui::Context, palette: &Palette) {
        let Some(session_id) = self.pending_session_stop else {
            return;
        };
        let Some(session) = self
            .store
            .sessions
            .iter()
            .find(|session| session.id == session_id)
            .cloned()
        else {
            self.pending_session_stop = None;
            return;
        };
        if session.status != SessionStatus::Active || self.cancellation_pending(session_id) {
            self.pending_session_stop = None;
            return;
        }
        let title = self.shown_title(&session);
        let status_kind = self.session_status_kind_for(&session);
        let status_view = session_status_view(&self.store.sessions, &session, status_kind);
        let project_name = self
            .store
            .projects
            .iter()
            .find(|project| project.id == session.project_id)
            .map(session_order::project_display_name)
            .unwrap_or_default();
        let agent_label = agent_choice_copy(&session.agent).0;
        let account = self
            .accounts
            .account_of_session(session.id)
            .and_then(|id| self.accounts.get(id))
            .cloned();
        let mut own_ports: Vec<u16> = self
            .session_ports(&session)
            .own
            .into_iter()
            .map(|entry| entry.port.port)
            .collect();
        own_ports.sort_unstable();
        own_ports.dedup();
        let port_list = own_ports
            .iter()
            .map(|port| format!(":{port}"))
            .collect::<Vec<_>>()
            .join(", ");
        let dependent_count = queued_dependency_count(&self.store.sessions, session.id);
        let pinned = self.is_session_pinned(session.id);
        let resumable = session.native_session_id.is_some();
        let interruption_warning = match status_view.kind {
            SessionStatusKind::Working => Some(tr(
                "エージェントが応答を生成中です。終了すると進行中の処理が中断されます。",
            )),
            SessionStatusKind::RunningCommand => Some(tr(
                "ターミナルでコマンドを実行中です。終了すると実行中のプロセスが中断されます。",
            )),
            SessionStatusKind::Waiting => Some(tr(
                "エージェントが回答を待っています。終了すると現在のやり取りが中断されます。",
            )),
            SessionStatusKind::Running => Some(tr(
                "ターミナルが稼働中です。終了すると実行中のプロセスが中断されます。",
            )),
            _ => None,
        };
        let mut close = dialog_escape(ctx, "session-stop");
        let mut confirmed = false;
        dialog(ctx, palette, "session-stop", DIALOG_WIDTH, |ui| {
            close |= dialog_title(
                ui,
                palette,
                DialogMark::Plain,
                tr("セッションを終了しますか？"),
                |_| {},
            );
            ui.add_space(SPACE_SM);
            dialog_body(ui, f32::INFINITY, |ui| {
                card_frame(palette).fill(palette.card).show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.horizontal(|ui| {
                        session_badge_with_account(
                            ui,
                            palette,
                            &session.agent,
                            status_view.kind,
                            18.0,
                            palette.card,
                            account.as_ref(),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            status_chip(ui, &status_view, 12.5, palette);
                            ui.add_space(SPACE_SM);
                            ui.with_layout(
                                egui::Layout::left_to_right(egui::Align::Center),
                                |ui| {
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(&title)
                                                .size(15.0)
                                                .strong()
                                                .color(palette.text_strong),
                                        )
                                        .truncate(),
                                    )
                                    .on_hover_text(&title);
                                },
                            );
                        });
                    });
                    ui.add_space(SPACE_XS);
                    ui.horizontal_wrapped(|ui| {
                        let mut has_fact = false;
                        let mut push_fact = |ui: &mut egui::Ui, text: &str, color: Color32| {
                            if has_fact {
                                meta_fact(ui, palette, text, color);
                            } else {
                                ui.label(RichText::new(text).size(12.0).color(color));
                                has_fact = true;
                            }
                        };
                        if !project_name.is_empty() {
                            push_fact(ui, &project_name, palette.text_muted);
                        }
                        push_fact(ui, agent_label, palette.text_muted);
                        if let Some(account) = &account {
                            push_fact(ui, &account.name, account.ink(palette));
                        }
                        if let Some(branch) = &session.branch {
                            push_fact(ui, &format!("{ICON_BRANCH} {branch}"), palette.branch);
                        }
                    });
                    if let Some(path) = &session.worktree_path {
                        ui.add_space(SPACE_XS);
                        ui.add(
                            egui::Label::new(
                                RichText::new(friendly_path(path))
                                    .size(11.5)
                                    .monospace()
                                    .color(palette.text_faint),
                            )
                            .truncate(),
                        )
                        .on_hover_text(path.display().to_string());
                    }
                });
                if let Some(warning) = interruption_warning {
                    ui.add_space(SPACE_SM);
                    banner(ui, palette, ICON_ATTENTION, palette.warning, warning);
                }
                if !own_ports.is_empty() {
                    ui.add_space(SPACE_SM);
                    banner(
                        ui,
                        palette,
                        ICON_ATTENTION,
                        palette.warning,
                        &tf!(
                            "このフォルダでポート（{ports}）が稼働しています。終了するとサーバーも止まる場合があります。",
                            ports = port_list
                        ),
                    );
                }
                if dependent_count > 0 {
                    ui.add_space(SPACE_SM);
                    banner(
                        ui,
                        palette,
                        ICON_ATTENTION,
                        palette.warning,
                        &tf!(
                            "このセッションの完了を待つ順番待ちセッションが {count} 件あります。終了するとブロック状態になります。",
                            count = dependent_count
                        ),
                    );
                }
                if pinned {
                    ui.add_space(SPACE_SM);
                    banner(
                        ui,
                        palette,
                        ICON_NOTICE,
                        palette.info,
                        tr("このセッションはピン留めされています。終了してもタブは開いたまま残ります。"),
                    );
                }
                ui.add_space(SPACE_SM);
                if resumable {
                    banner(
                        ui,
                        palette,
                        ICON_NOTICE,
                        palette.info,
                        tr("会話履歴は保存されており、あとから「履歴」から再開できます。ファイルや worktree は削除されません。"),
                    );
                } else if session.agent == "terminal" {
                    ui.add(
                        egui::Label::new(
                            RichText::new(tr(
                                "ターミナルプロセスを終了します。フォルダ内のファイルや worktree はそのまま残ります。",
                            ))
                            .size(12.5)
                            .color(palette.text_muted),
                        )
                        .wrap(),
                    );
                } else {
                    ui.add(
                        egui::Label::new(
                            RichText::new(tr(
                                "実行中の CLI を終了します。ファイルや worktree はそのまま残りますが、会話 ID がないため履歴からは再開できません。",
                            ))
                            .size(12.5)
                            .color(palette.text_muted),
                        )
                        .wrap(),
                    );
                }
            });
            dialog_rule(ui, palette);
            let (_, (pressed, cancelled)) = dialog_buttons(
                ui,
                |_| {},
                |ui| {
                    (
                        danger_button(ui, palette, tr("終了する")).clicked(),
                        secondary_button(ui, tr("キャンセル")).clicked(),
                    )
                },
            );
            confirmed = pressed;
            close |= cancelled;
        });
        if confirmed {
            self.pending_session_stop = None;
            self.stop_session(session_id);
        } else if close {
            self.pending_session_stop = None;
        }
    }
}
