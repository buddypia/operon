# Plan: Show official CLI icons and Mac-equivalent AI plan usage on iPhone

## Goal
1. Display the bundled official CLI vendor icons everywhere on iPhone/iPad (including conversation bubbles, empty agent placeholder, launch-model sheet title & default option, and quota pool icons).
2. Send Mac's AI plan & usage snapshot (`account_usage`) over the existing encrypted remote connection without exposing local paths/secrets or crowding out sessions, and support `refresh_usage` under all permission modes.
3. Mirror Mac's AI Plan & Usage UI on iPhone/iPad — a horizontal usage strip in HomeView, a detailed sheet with account switcher tabs, quota windows/buckets with bars and reset countdowns, and a 4-column local-log token grid — plus per-CLI usage hints on the New Session launch rows so users can decide which CLI to launch.

## Files that change

| File | Role |
|---|---|
| `src/remote/protocol.rs` | Add `Eq`-safe `RemoteAccountUsageEntry` DTOs, `RemoteLayout.account_usage`, `RemoteEvent::Snapshot.account_usage`, and `RemoteCommand::RefreshUsage` (`ReadOnly`+) |
| `src/agents/accounts.rs` | Add `AccountBadge::wire_name` and `AgentAccount::badge_wire_name` |
| `src/app/account_usage.rs` | Carry `badge_kind` and `limits_recorded_at` on `UsageEntry` and add `OperonApp::remote_account_usage` without paths or secrets |
| `src/remote/ui.rs` | Attach `remote_account_usage()` to `remote_layout()` and handle `RemoteWorkspaceAction::RefreshUsage` |
| `src/remote/bridge.rs` | Budget `account_usage` after sessions and flags so sessions are never displaced; handle `RefreshUsage` reply/audit |
| `ios/OperonRemoteKit` | Wire DTOs, `refreshUsage` command, `AccountUsageFormatting`, and unit tests |
| `ios/OperonRemoteApp` | Official CLI icons everywhere, `AccountUsageStrip`, `AccountUsageSheet`, launch-row usage subtitles, and connection-manager refresh |
| `ios/OperonRemote.xcodeproj` | Regenerate project file via `xcodegen` to register `AccountUsageViews.swift` |
| `docs/features/settings/spec.md` | Document `account_usage` in remote snapshots and `refresh_usage` |
| `docs/features/status-detection/spec.md` | Document `UsageEntry` export fields and `remote_account_usage` |
| `docs/REMOTE_PROTOCOL.md`, `ios/README.md` | Document protocol fields and mobile usage UI |
| `src/tests.rs` | Add `remote_421_*` tests covering round-trip, secret/path exclusion, snapshot budget, and `ReadOnly` refresh |

## Decisions
- Use integer tenths-of-percent (`used_tenths: u16`) and integer millidollars (`milli_usd`) on the wire, and epoch timestamps (`recorded_at`) rather than relative ages, so `RemoteLayout` retains exact `PartialEq, Eq` without diff churn every 250 ms.
- Fit `account_usage` inside `REMOTE_MAX_SNAPSHOT_BYTES` strictly after sessions and `pinned`/`unread` flags, so usage telemetry can never crowd out sessions.
- Map `StatusLineInstallState::UserOwned(_)` and disabled hooks to enum-like hint tokens (`statusline_user_owned`, `hooks_disabled`) instead of sending local config paths, `account.path`, or env var names.
- Allow `refresh_usage` in `ReadOnly`, `ChatAndApprove`, and `FullControl` modes since it only triggers a local refresh on the Mac host.
- Normalize CLI names (`claude-code` -> `claude`, `antigravity`/`agy` -> `gemini`) in `OperonRemoteKit` so official vendor icons and usage entries match reliably across surfaces.
