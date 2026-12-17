# Intent: add opt-in zero-knowledge E2EE mobile remote CLI access and self-hostable Cloudflare relay

- **Status**: approved
- **Opened**: 2026-12-17

## Problem

The person asked:
- 「이거 내가 모바일 앱 만들고 모바일에서 원격으로 CLI를 접속해서 이용할 수 있도록 개선해 줄 수 있어? 어떤 방식으로 해야지 시큐리티가 안전한지? CloudFlare와 GCP등 쓸 수 있어」
- 「방식A인 경우는 다른사람도 쓸 수 있어? 이거 OSS잖아.」
- 「그럼 진행해줘. Tailscale인 경우 포트문제때문에 이 컴퓨터는 안되는것 같더라고.」

Users behind corporate/carrier NATs or restrictive firewalls often cannot use inbound SSH or Tailscale UDP hole-punching (`Tailscale인 경우 포트문제때문에 이 컴퓨터는 안되는것 같더라고`). Meanwhile, because Operon is open-source and local-first, any remote capability must remain strictly **opt-in (default off)**, **zero-knowledge** (an untrusted relay sees neither credentials nor plaintext prompts/terminal output), and **self-hostable** by any OSS user on their own Cloudflare Workers account using the `cf` CLI without proprietary cloud lock-in.

## Who feels it, and when

- Operon users who want to monitor active coding agents, inspect terminal output, respond to approval prompts, or send follow-up instructions from a phone while away from their Mac, including on networks that block Tailscale UDP ports.
- Self-hosters and OSS adopters deploying `relay/` to Cloudflare Workers + Durable Objects with zero trust in intermediate relays.

## Desired outcome

1. Users can explicitly opt in under **設定 → リモート接続** (`SettingsSection::Remote`), paste a self-hosted `https://` relay URL (plus optional deploy token), and start an outbound-only `wss://` (`443`) host bridge (`src/remote/`).
2. A single-use 300-second pairing QR code / link puts pairing secrets strictly in the `#pair=` URL fragment so servers never log them, authenticates both peers with a 3-flight P-256 ECDSA + ECDH + HKDF-SHA256 + HMAC-SHA256 handshake, and encrypts all traffic with AES-256-GCM and monotonic sequence numbers (`docs/REMOTE_PROTOCOL.md`).
3. Three explicit permission modes (`ReadOnly`, `ChatAndApprove`, `FullControl`), a 1-click Kill Switch, per-device revocation (`4001`), rate limiting, and a redacted JSONL audit trail keep unattended execution safe.
4. Any OSS user can self-host `relay/` on Cloudflare Workers + SQLite-backed Durable Objects + Workers Static Assets (`cf` CLI via `cloudflare.config.ts`) and connect immediately with the bundled zero-dependency strict-CSP Mobile PWA and optional payloadless VAPID Web Push wakeup.

## Constraints this change inherits

- Default disabled; zero remote connections opened unless opted in and enabled.
- Permissive pure-Rust / macOS-native Cargo dependencies only (`MIT`, `Apache-2.0`, `BSD-3-Clause`).
- Sensitive sidecar files (`remote_identity.json`, `remote_state.json`, `remote_audit.jsonl`) created under `0700` directories / `0600` file modes with atomic replacement.
- Outbound-only TLS/WSS on TCP `443`; no HTTP listeners, no mDNS, no Tailscale UDP dependency.
- Relay written with `cf` (`cf@^1.0.0-beta.21` / `cloudflare.config.ts`) with zero Wrangler usage.
- All `#[test]` functions live in `src/tests.rs`; user-facing strings use `tr`/`tf!` with sorted EN/KO entries in `src/i18n_tables.rs`; documentation kept synchronized across `README.md`, `README.ja.md`, and `README.ko.md`.

## Systems likely affected

`Cargo.toml`, `Cargo.lock`, `src/main.rs`, `src/remote.rs`, `src/remote/config.rs`, `src/remote/crypto.rs`, `src/remote/protocol.rs`, `src/remote/bridge.rs`, `src/remote/ui.rs`, `src/app.rs`, `src/app/screens.rs`, `src/i18n_tables.rs`, `src/tests.rs`, `relay/`, `.gitignore`, `docs/REMOTE_PROTOCOL.md`, `docs/features/index.yaml`, `docs/features/settings/brief.md`, `docs/features/settings/spec.md`, `README.md`, `README.ja.md`, `README.ko.md`, `CHANGELOG.md`.
