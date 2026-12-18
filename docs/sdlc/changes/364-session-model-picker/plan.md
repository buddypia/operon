# Plan — Change 364: Dynamic Session Model Picker

## Files that change

| File | Role |
|---|---|
| `src/agents/models.rs` | Dynamic per-CLI model catalog (Codex cache, `agy models`, `grok models`, Claude aliases) + MRU merge |
| `src/agents.rs` | Wire `mod models` |
| `src/agents/settings.rs` | `RecentAgentSettings.recent_models` MRU storage and sanitization |
| `src/app.rs` | Hold `AgentModelCatalog`, start refresh on startup/tool recheck, poll each frame |
| `src/app/launch_menu.rs` | Model override launch path, `+` menu model submenu, shared model picker UI helper |
| `src/app/screens.rs` | Launch sheet and Handoff model pickers |
| `src/i18n_tables.rs` | EN/KO rows for new picker labels, remove unused placeholder row |
| `src/remote/protocol.rs`, `src/remote/bridge.rs`, `src/remote/ui.rs` | `launch_models` in snapshot and optional `model` in `CreateSession` |
| `ios/OperonRemoteKit/Sources/OperonRemoteKit/RemoteProtocol.swift` | Swift protocol mirror for `launch_models` and `createSession(..., model:)` |
| `ios/OperonRemoteApp/RemoteConnectionManager.swift`, `ios/OperonRemoteApp/Views/WorkspaceViews.swift` | iOS `LaunchModelSheet` with search and direct input |
| `docs/features/index.yaml`, `docs/features/domains.yaml`, `docs/features/new-session/spec.md` | Register `src/agents/models.rs` under `new-session` |
| `src/tests.rs`, `ios/OperonRemoteKit/Tests/OperonRemoteKitTests/TerminalTextTests.swift` | Unit tests for parsers, MRU, overrides, and remote roundtrip |
