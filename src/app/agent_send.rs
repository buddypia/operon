//! Text Operon hands to an agent's pane on a click: review notes, a commit
//! failure, a code excerpt, a terminal error (change 342). tmux runs off the
//! frame, as typed input does; the notice waits for its answer.

use crate::*;

/// What a send was for, so its answer can say so.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum AgentSend {
    /// Review notes: the project they belong to, and how many went.
    DiffComments {
        project: Uuid,
        count: usize,
    },
    CommitFix,
    CodeContext,
    TerminalError,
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
            AgentActivity::Working => Some(tr("エージェントの応答が終わるまで待ってください。")),
            AgentActivity::AwaitingInput => {
                Some(tr("エージェントが回答を待っています。先に答えてください。"))
            }
            AgentActivity::Idle => None,
        }
    }

    /// Pastes the text into the session's pane and presses Enter, off the
    /// frame: a pane under load used to hold the window for up to tmux's five
    /// seconds. `text` is built off the frame too, for a prompt that reads
    /// git. A second click while one send to the pane is in flight is the
    /// same click twice and starts nothing.
    pub(crate) fn send_to_agent(
        &mut self,
        session_id: Uuid,
        tmux_name: String,
        sent: AgentSend,
        text: impl FnOnce() -> String + Send + 'static,
    ) {
        let send = move || {
            let input = [
                TerminalInput::Text(text()),
                TerminalInput::Key("Enter".into()),
            ];
            let result = tmux_send_input(&tmux_name, &input).map_err(|error| error.to_string());
            BackgroundResult::AgentInputSent {
                session_id,
                sent,
                result,
            }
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
        self.notice = Some(match (sent, result) {
            (AgentSend::DiffComments { project, count }, Ok(())) => {
                self.diff_annotations.mark_sent(project);
                self.diff_comments_dirty = true;
                self.persist_diff_comments();
                tf!("コメント {p0} 件をエージェントに送りました。", p0 = count)
            }
            (AgentSend::DiffComments { .. }, Err(error)) => {
                tf!("コメントを送れませんでした: {error}", error = error)
            }
            (AgentSend::CommitFix, Ok(())) => {
                tr("コミット失敗の修正プロンプトをエージェントに送りました。").into()
            }
            (AgentSend::CommitFix, Err(error)) => {
                tf!("ターミナルに入力を送れませんでした: {error}", error = error)
            }
            (AgentSend::CodeContext, Ok(())) => tr("コード文脈をエージェントに送りました。").into(),
            (AgentSend::CodeContext, Err(error)) => {
                tf!("エージェントに送れませんでした: {error}", error = error)
            }
            (AgentSend::TerminalError, Ok(())) => {
                tr("直近のエラーをエージェントに送りました。").into()
            }
            (AgentSend::TerminalError, Err(error)) => {
                tf!("エラーを送れませんでした: {error}", error = error)
            }
        });
    }
}
