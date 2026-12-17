# Plan: opt-in zero-knowledge E2EE mobile remote CLI access and self-hostable Cloudflare relay

- **Spec**: `./spec.md`
- **Status**: approved

## Files that change

| File | Change |
|---|---|
| `Cargo.toml`, `Cargo.lock` | Add permissive pure-Rust crypto/QR/WS dependencies (`p256`, `aes-gcm`, `hkdf`, `hmac`, `sha2`, `subtle`, `rand_core`, `base64`, `qrcode`, `tungstenite`). |
| `src/remote.rs`, `src/remote/config.rs` | Sidecar remote config/identity/audit store (`0700`/`0600`), relay URL validation (`https://` or loopback `http://`), permission modes. |
| `src/remote/crypto.rs`, `src/remote/protocol.rs` | P-256 ECDH + ECDSA + HKDF-SHA256 + HMAC-SHA256 3-flight handshake, AES-256-GCM framing with monotonic replay guard, single-use `#pair=` QR pairing payload/TTL, deterministic vector helpers. |
| `src/remote/bridge.rs` | Outbound WSS host bridge (`/ws/host/:channelId`), per-peer token-bucket rate limiter, session snapshot publisher, ChatAndApprove / FullControl command routing, Emergency Stop & per-device revocation (`control.allowlist` / `control.pairing` / `control.push_notify`). |
| `src/remote/ui.rs`, `src/app.rs`, `src/app/screens.rs`, `src/main.rs` | Wire `mod remote`, 6th Settings section (`SettingsSection::Remote`), native QR code rendering, paired device/audit UI, topbar pill when enabled. |
| `src/i18n_tables.rs` | Add 49 sorted JA→EN and JA→KO translation rows for Remote UI copy. |
| `src/tests.rs` | Add 11 `remote_350_*` unit + live WS loopback tests and update settings section count expectations. |
| `relay/` | Add self-hostable Cloudflare Workers + SQLite Durable Objects (`ChannelRelay`) relay (`cf` CLI / `cloudflare.config.ts`), zero-payload VAPID Web Push wakeup, zero-dep strict-CSP Mobile PWA (`relay/public/`), and Node test suite (`relay/tests/`). |
| `.gitignore` | Ignore `relay/node_modules/`, `relay/dist/`, and `relay/.cloudflare/`. |
| `docs/REMOTE_PROTOCOL.md`, `relay/README.md`, `README*.md`, `CHANGELOG.md`, `docs/features/index.yaml`, `docs/features/domains.yaml`, `docs/features/settings/brief.md`, `docs/features/settings/spec.md`, `docs/features/app-shell/spec.md` | Document `v1` protocol + test vectors, `cf` self-hosting setup, synchronized tri-lingual README opt-in Remote docs, domain ownership (`src/remote.rs src/remote/`), settings feature brief & spec (plus `src/main.rs` `app-shell` spec reference), and changelog entry. |

## Steps

1. Add locked Rust crypto/QR/WS dependencies in `Cargo.toml` / `Cargo.lock` and implement `src/remote/` (`config`, `crypto`, `protocol`, `bridge`, `ui`) plus app/settings/i18n wiring.
2. Add comprehensive `remote_350_*` unit, permission, rate-limit, audit-redaction, cross-language vector, and live loopback WS E2E tests in `src/tests.rs`.
3. Build `relay/` (Cloudflare Workers + SQLite Durable Object + VAPID + Mobile PWA + `cf` build script) with strict CSP headers and matching WebCrypto tests.
4. Write `docs/REMOTE_PROTOCOL.md`, `relay/README.md`, synchronized `README.md`/`README.ja.md`/`README.ko.md`, `CHANGELOG.md`, feature docs, and SDLC change 350 artifacts.
5. Verify all Rust, Node/CF, band, approval, readiness, mutation, review, and landing gates before committing on `feature/350-mobile-remote-relay`.

## Proof of completion

- `cargo fmt --check`
- `cargo clippy --locked -- -D warnings`
- `cargo test --locked`
- `npm --prefix relay run typecheck`
- `npm --prefix relay test`
- `npm --prefix relay run build`
- `DO_NOT_TRACK=1 npx --prefix relay cf deploy --dry-run --prebuilt`
- `bash scripts/check-bands.sh`
- `bash scripts/check-approvals.sh docs/sdlc/changes/350-mobile-remote-relay`
- `bash scripts/check-readiness.sh docs/sdlc/changes/350-mobile-remote-relay`
- `python3 docs/sdlc/changes/350-mobile-remote-relay/mutations.py`
- `bash scripts/check-review.sh --index --all`
- `bash scripts/check-landing.sh HEAD origin/main`
