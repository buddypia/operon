//! Text Operon hands to an agent's pane on a click: review notes, a commit
//! failure, a code excerpt, a terminal error (change 342), a reply from a row
//! and a broadcast (change 440). tmux runs off the frame, as typed input does;
//! the notice waits for its answer.

use crate::*;

/// What a send was for, so its answer can say so.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum AgentSend {
    /// Review notes: the project they belong to, and how many went.
    DiffComments {
        project: Uuid,
        count: usize,
    },
    /// PR CI failures and review feedback sent to an agent session.
    PrFeedback {
        pr_number: u64,
        count: usize,
    },
    CommitFix,
    CodeContext,
    TerminalError,
    /// Visual UI context captured from the browser or visual inspector.
    VisualContext {
        count: usize,
    },
    /// What the person wrote in the row of a session that waits.
    Reply {
        text: String,
    },
}

/// Hands `text` to the agent in `target`, unless its screen, looked at now,
/// shows that it would not reach the composer: what the click went by is up to
/// a poll old.
pub(crate) fn message_agent(agent: &str, target: &str, text: String) -> UiResult<()> {
    let screen = tmux_capture_screen(target).map_err(|error| error.to_string())?;
    if let Some(withheld) = withholds_message(agent, &screen) {
        return Err(withheld_reason(withheld).to_owned());
    }
    let input = [
        TerminalInput::Text(text),
        TerminalInput::Key("Enter".into()),
    ];
    tmux_send_input(target, &input).map_err(|error| error.to_string())
}

fn withheld_reason(withheld: Withheld) -> &'static str {
    match withheld {
        Withheld::Working => tr("エージェントの応答が終わるまで待ってください。"),
        Withheld::Asking => tr("エージェントが回答を待っています。先に答えてください。"),
        Withheld::Covered => {
            tr("エージェントの画面に入力欄が出ていません。画面を確かめてください。")
        }
    }
}

impl OperonApp {
    /// Whether a running session has an agent in it to read what is sent. A
    /// shell would run the text, and a command take it as its input.
    pub(crate) fn has_an_agent(&self, session: &Session) -> bool {
        session.status == SessionStatus::Active
            && !is_plain_terminal(&session.agent)
            && self.terminal_front_for(session).is_none()
    }

    /// Why nothing can be sent to this agent now. Mid-turn is exactly when a
    /// paste gets cut in half, and the Enter after it answers a question that
    /// is up.
    pub(crate) fn agent_send_refusal(&self, session_id: Uuid) -> Option<&'static str> {
        match self.session_activity_for(session_id)? {
            AgentActivity::Working => Some(withheld_reason(Withheld::Working)),
            AgentActivity::AwaitingInput => Some(withheld_reason(Withheld::Asking)),
            AgentActivity::Idle => None,
        }
    }

    /// Pastes the text into the agent's pane and presses Enter, off the
    /// frame: a pane under load used to hold the window for up to tmux's five
    /// seconds. `text` is built off the frame too, for a prompt that reads
    /// git. A second click while one send to the pane is in flight is the
    /// same click twice and starts nothing.
    pub(crate) fn send_to_agent(
        &mut self,
        session_id: Uuid,
        sent: AgentSend,
        text: impl FnOnce() -> String + Send + 'static,
    ) {
        let mut sessions = self.store.sessions.iter();
        let Some(session) = sessions.find(|session| session.id == session_id) else {
            return;
        };
        let (agent, target) = (session.agent.clone(), self.agent_target(session));
        let send = move || BackgroundResult::AgentInputSent {
            session_id,
            sent,
            result: message_agent(&agent, &target, text()),
        };
        self.spawn_background(BackgroundKey::AgentSend(session_id), send);
    }

    /// The answer to `send_to_agent`. Review notes count as sent only once
    /// tmux took them.
    pub(crate) fn finish_agent_send(
        &mut self,
        session_id: Uuid,
        sent: AgentSend,
        result: UiResult<()>,
    ) {
        self.background_tasks
            .remove(&BackgroundKey::AgentSend(session_id));
        if let Err(error) = result {
            let said = match sent {
                AgentSend::DiffComments { .. } => {
                    tf!("メモを送れませんでした: {error}", error = error)
                }
                AgentSend::PrFeedback { pr_number, .. } => {
                    self.finish_pr_feedback_send(session_id, false);
                    tf!(
                        "PR #{pr_number} のフィードバックを送れませんでした: {error}",
                        pr_number = pr_number,
                        error = error
                    )
                }
                AgentSend::CommitFix => {
                    tf!("ターミナルに入力を送れませんでした: {error}", error = error)
                }
                AgentSend::CodeContext => {
                    tf!("エージェントに送れませんでした: {error}", error = error)
                }
                AgentSend::TerminalError => {
                    tf!("エラーを送れませんでした: {error}", error = error)
                }
                AgentSend::VisualContext { .. } => {
                    tf!("UI コンテキストを送れませんでした: {error}", error = error)
                }
                AgentSend::Reply { text } => {
                    self.keep_waiting_reply(session_id, text);
                    tf!("返信を送れませんでした: {error}", error = error)
                }
            };
            self.notice_failed(said);
            return;
        }
        let said = match sent {
            AgentSend::DiffComments { project, count } => {
                self.diff_annotations.mark_sent(project);
                self.diff_comments_dirty = true;
                self.persist_diff_comments();
                tf!("メモ {p0} 件をエージェントに送りました。", p0 = count)
            }
            AgentSend::PrFeedback { pr_number, count } => {
                self.finish_pr_feedback_send(session_id, true);
                tf!(
                    "PR #{pr_number} のフィードバック {count} 件をエージェントに送りました。",
                    pr_number = pr_number,
                    count = count
                )
            }
            AgentSend::CommitFix => {
                tr("コミット失敗の修正プロンプトをエージェントに送りました。").to_owned()
            }
            AgentSend::CodeContext => tr("コード文脈をエージェントに送りました。").to_owned(),
            AgentSend::TerminalError => tr("直近のエラーをエージェントに送りました。").to_owned(),
            AgentSend::VisualContext { count } => tf!(
                "UI コンテキスト {count} 件をエージェントに送りました。",
                count = count
            ),
            AgentSend::Reply { .. } => tr("返信を送りました。").to_owned(),
        };
        self.notice_briefly(said);
    }
}
