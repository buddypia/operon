//! What a background job that panicked leaves waiting on screen (change 341).
//! Change 336 gave the job's key back; the states its result would have
//! cleared are cleared here, as a failure.

use crate::*;

impl OperonApp {
    /// A launch that panicked left its session starting and its window counting.
    /// A file that panicked while opening was an empty tab the person could
    /// type into and save over the file. A model download kept its handle and
    /// refused every later fetch. Where the key says everything the result
    /// would have carried, the job's own failure is sent, so the arm that
    /// handles a failure handles this one too. A folder being made, or a
    /// restore, is cleared here, as its arm clears it.
    pub(crate) fn release_panicked_job(&mut self, key: &BackgroundKey, message: &str) {
        let error = message.to_owned();
        let failure = match key {
            BackgroundKey::SessionStart(session_id) => BackgroundResult::SessionStarted {
                session_id: *session_id,
                result: Err(error),
            },
            BackgroundKey::EmptySessionStart(session_id) => BackgroundResult::EmptySessionStarted {
                session_id: *session_id,
                result: Err(error),
            },
            BackgroundKey::FileOpen(document) => BackgroundResult::FileOpened {
                document: document.clone(),
                generation: self
                    .file_open_generations
                    .get(document)
                    .copied()
                    .unwrap_or(0),
                decoded_image: None,
                result: Err(error),
            },
            BackgroundKey::ModelDownload => BackgroundResult::ModelChecked {
                key: BackgroundKey::ModelDownload,
                state: ModelState::Failed(error),
            },
            BackgroundKey::FolderCreate => {
                if let Some(picker) = self.folder_picker.as_mut() {
                    picker.creating = false;
                    picker.question = None;
                }
                return;
            }
            BackgroundKey::MarkdownRender(document) => {
                if let Some(entry) = self.markdown_async_renders.get_mut(document) {
                    entry.in_flight = false;
                }
                return;
            }
            BackgroundKey::MarkdownAsset(key) => {
                self.markdown_assets
                    .insert(key.clone(), file_viewer::MarkdownAssetEntry::Error(error));
                return;
            }
            BackgroundKey::ArchivePreview(document, _) => {
                if let Some(RichViewerUiState::Archive(state)) =
                    self.rich_viewer_states.get_mut(document)
                {
                    state.preview_loading = false;
                }
                return;
            }
            BackgroundKey::HexSearch(document) => {
                if let Some(RichViewerUiState::BinaryHex(state)) =
                    self.rich_viewer_states.get_mut(document)
                {
                    state.search_in_flight = false;
                    state.search_error = Some(error);
                }
                return;
            }
            BackgroundKey::FullHistoryImport(import_id) => {
                if self
                    .restore_progress
                    .as_ref()
                    .is_some_and(|progress| progress.import_id == *import_id)
                {
                    self.restore_progress = None;
                }
                return;
            }
            BackgroundKey::PrFeedback(project_id, pr_number) => {
                BackgroundResult::PrFeedbackLoaded {
                    project_id: *project_id,
                    pr_number: *pr_number,
                    result: Err(error),
                }
            }
            BackgroundKey::AgentSend(session_id) => {
                self.pending_pr_feedback_sends.remove(session_id);
                self.waiting_reply_drafts.remove(session_id);
                self.notice_failed(error);
                return;
            }
            BackgroundKey::BrowserHubMarkdown(tab_id, path) => {
                BackgroundResult::BrowserHubMarkdownLoaded(*tab_id, path.clone(), Err(error))
            }
            _ => return,
        };
        let _ = self.background_sender.send(failure);
    }
}
