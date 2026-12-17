# Screen: Remote Settings section and topbar status pill

- **Status**: approved

## Changes to drawn screens

1. **Settings navigation rail (`src/app/screens.rs`, `src/remote/ui.rs`)**:
   - Adds a 6th section, `SettingsSection::Remote` (`tr("リモート接続")`), using `ICON_DEVICE_MOBILE` / phone glyph in the existing settings sidebar rail alongside General, Launch, Notifications, Keybindings, and Tools.
2. **Settings → リモート接続 detail panel (`src/remote/ui.rs`)**:
   - **Emergency Stop / Kill Switch banner** (danger tint when active or prominent toggle when enabled): 1-click button to halt remote bridges and disconnect all mobile clients immediately.
   - **Connection & Relay card**: Outbound-only status indicator, Enable toggle (`tr("モバイルからのリモート接続を有効にする")`), `https://` relay URL field, optional `RELAY_DEPLOY_TOKEN` masked field, save/apply action, and self-hosting hint pointing to `relay/README.md`.
   - **Permission mode selector**: 3-way segmented selector (`読み取り専用`, `対話と承認`, `フル操作`) with concise behavior description underneath.
   - **QR Pairing card**: "New Pairing Code (300s)" action rendering a native `qrcode`-derived matrix inside the dark/light/high-contrast canvas with countdown timer (`mm:ss`), clickable/copyable `#pair=` URL button, and active single-use status badge.
   - **Paired Devices list**: Per-device row showing client label, pairing date, last-seen timestamp, and a danger `Revoke` button that ejects active sessions (`4001`).
   - **Recent Audit Log**: Compact monospaced preview of recent redacted events (`pair`, `connect`, `cmd`, `revoke`, `kill_switch`).
3. **Top bar indicator (`src/app.rs`)**:
   - Shows a quiet remote status pill ONLY while remote access is enabled (disconnected / connected device count / Emergency Stopped), opening Settings → リモート接続 on click. Hidden when remote access is disabled.
