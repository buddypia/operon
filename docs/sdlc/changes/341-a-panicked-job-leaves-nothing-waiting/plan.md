# Plan: a panicked job leaves nothing waiting

- **Spec**: n/a (`bugfix` route — the finding is below)
- **Approved**: 2026-12-09 (the person's 「333 承認。他も承認するから全て進めて」, approvals.log)
- **Status**: approved

## The finding

Change 336 catches a background job's panic and sends `JobPanicked` with
the job's key. The key leaves `background_tasks`, so the work can be asked
for again. Some jobs, though, set state before they start that only their
result clears. A panic skips the result, so that state stays:

- `SessionStart` and `EmptySessionStart`:
  - the session stays `Starting`, stored;
  - the launch window keeps counting, and while it shows, the folder picker
    and the launch sheet stay shut;
  - a launch asked to be quiet stays in `quiet_launches`, so the session's
    next launch reports nothing.
- `FileOpen`: the tab was pushed with an empty buffer and no `read_only`
  reason. Once the key is gone it reads as an empty, editable file, and
  typing and saving writes that over the file on disk.
- `ModelDownload`: `knowledge.download` keeps its handle, and
  `start_model_download` returns early while a handle is there. No later fetch
  starts until the app restarts.
- `FolderCreate`: `picker.creating` stays true, so the sheet keeps waiting.
- `FullHistoryImport`: the restore window stays and keeps counting. It says
  the restore goes on, and while it shows, the folder picker stays shut.

## The fix

The `JobPanicked` arm calls `release_panicked_job` (`src/app/panicked_job.rs`).

For a key that names everything its result carries, it sends the job's own
failure back into the channel: `SessionStarted`, `EmptySessionStarted`,
`FileOpened` with `Err(message)`, and `ModelChecked` with `Failed(message)`.
The arm that handles a real failure then handles this one:

- it marks the session `Failed`, shows the failure with a retry in the
  launch window, and drops the quiet wish;
- it makes the tab read-only with ファイルを開けませんでした;
- it drops the download handle and offers 再試行.

Two results carry more than the key holds. For those, the release does what
their arm does on a failure:

- `FolderCreate` → `creating = false` and `question = None`;
- `FullHistoryImport(id)` → the restore window closes if it is this
  restore's.

Every other key keeps change 336's handling. The notice that the work stopped
and can be run again is unchanged. A failure arm that sets its own notice
replaces it, as it would for a real failure.

## Files that change

- `src/app.rs` (the arm's call and the module line), `src/app/panicked_job.rs` (new)
- `docs/features/index.yaml`, `docs/features/domains.yaml`: the new module
  belongs to app-shell and to the shell domain, which own the app's
  background work
- `src/tests.rs`, `CHANGELOG.md`, and this change's records

## Verification

- `a_panicked_job_leaves_nothing_waiting_on_screen` panics each of the seven
  jobs through `spawn_background` and checks:
  - the tab is read-only with the panic's message;
  - the download handle is gone and the model reads `Failed`;
  - the sheet is not creating;
  - another restore's window stays, and this restore's closes;
  - each launch is `Failed`, its window shows the failure, and a quiet
    launch is not left quiet.
- Failing first: with main's `src/app.rs` and no `src/app/panicked_job.rs`,
  the test builds and fails at the tab.
- `mutations.py` turns off each arm, the send and the call, one at a time.

## Risks

- A failure sent back runs the real failure arm, so it persists the store
  as a real launch failure does. A store that cannot be written is handled
  there, as for any failure.

## What this change does not do

- Other keys keep change 336's handling. For most of them the only waiting
  state is the key itself, for example a row's spinner that reads
  `background_tasks`.
