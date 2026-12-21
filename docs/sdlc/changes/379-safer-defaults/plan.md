# Plan: the defaults that decide what runs unasked are the safe ones

- **Spec**: `./spec.md`
- **Status**: proposed

## Files that change

- `src/store.rs`: default off; `remote_added_projects`.
- `src/app/launch_projects.rs`, `src/remote/ui.rs`: a phone's `AddProject`
  registers through `register_project_folder_from_remote`.
- `src/app/relaunch.rs`, `src/app.rs`: the launch drops auto-approval for a
  project a phone added.
- `src/tmux/hooks.rs`: `hook_endpoint_guard`, emitted by `hook_handoff`.
- `src/remote/config.rs`: `ReadOnly` default.
- `src/remote/agent_view.rs`, `src/git/ports.rs`, `src/history.rs`: masking.
- `relay/src/auth.ts`, `relay/src/channel_do.ts`, relay tests and README.
- `src/tests.rs`, `docs/MANUAL*.md`, `docs/features/*/spec.md`.

## Risks

- Existing installs keep `auto_approve_workspace_prompts: true` if they had it;
  only fresh installs and stores without the field change.
- An older build that saves the store drops `remote_added_projects`, so a
  downgrade forgets which projects a phone added.
- The guard forks one `find` per hook call that carries an endpoint.
- A relay deployed before `npm run auth:set-password` now answers 503 until
  both secrets are set.

## Proof of completion

`verification.yaml`, re-run by CI on the branch head.
