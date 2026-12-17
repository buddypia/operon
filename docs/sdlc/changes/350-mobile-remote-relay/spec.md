# Spec: opt-in zero-knowledge E2EE mobile remote CLI access and self-hostable Cloudflare relay

- **Intent**: `./intent.md`
- **Status**: approved

## Requirements

1. Remote access defaults to disabled (`enabled: false`, empty relay URL, `ChatAndApprove` default mode only once enabled), stores host secrets and paired devices in dedicated `0700` directories / `0600` sidecar files (`remote_identity.json`, `remote_state.json`, `remote_audit.jsonl`) outside `store.json`, and cleans legacy/missing fields leniently. Pinned by `remote_350_default_settings_disabled_and_sidecar_permissions`.
2. Relay URL validation accepts only `https://` URLs (allowing `http://` strictly for loopback hosts `127.0.0.1`, `localhost`, `[::1]`) and rejects queries, fragments, and embedded userinfo credentials before persisting or connecting outbound WSS. Pinned by `remote_350_relay_url_validation_rules`.
3. Pairing offers are single-use with a `300`-second TTL, compute deterministic `pairing_gate_hash`, and encode the pairing payload exclusively inside the `#pair=` URL fragment rather than URL query parameters. Pinned by `remote_350_pairing_uri_uses_fragment_and_single_use_ttl`.
4. The 3-flight mutual E2EE handshake (`hello` → `server_hello` → `client_finish`) authenticates long-term P-256 identity signatures (`hsig`, `csig`), verifies constant-time HMAC-SHA256 `pair_proof` in `"pair"` mode while consuming the single-use offer, derives directional `k_h2c` / `k_c2h` keys via HKDF-SHA256, and round-trips AES-256-GCM encrypted frames in both directions. Pinned by `remote_350_e2ee_three_flight_handshake_and_session_roundtrip`.
5. Decryption rejects replayed sequence numbers (`seq < next_rx_seq`), tampered ciphertext/AAD tags, swapped direction tags (`h2c` on `c2h` receiver), and wrong `pair_proof` values. Pinned by `remote_350_e2ee_rejects_replay_tamper_wrong_dir_and_wrong_pair_proof`.
6. Both the Rust host implementation (`src/remote/crypto.rs`) and WebCrypto PWA client (`relay/public/crypto.js`) match identical deterministic `v1` cryptographic test vectors (`t1`, `pairing_gate_hash`, `client_allow_hash`, `shared_secret`, `pair_proof`, `k_h2c`, `k_c2h`, and AES-256-GCM ciphertext/tag). Pinned by `remote_350_e2ee_cross_language_test_vectors`.
7. Host command authorization enforces the active `RemotePermissionMode`: `ReadOnly` allows session selection/refresh only; `ChatAndApprove` adds `send_message` and `approve_prompt`; `FullControl` unlocks `raw_input`, plus a 1-click Emergency Stop toggle immediately disables execution. Pinned by `remote_350_permission_matrix_read_only_chat_and_full_control`.
8. Permitted `raw_input` tokens (`text:...`, `enter`, `esc`, `up`, `down`, `ctrl_c`, `backspace`, `tab`) translate cleanly into bounded `TerminalInput` steps sent to tmux without arbitrary shell injection. Pinned by `remote_350_raw_input_to_terminal_inputs_mapping`.
9. Per-peer token-bucket rate limiting caps excessive command bursts (`RATE_LIMIT_BURST = 30`) and oversized frames (`MAX_CIPHERTEXT_BYTES = 65_536`, `MAX_DECRYPTED_JSON_BYTES = 32_768`, `MAX_COMMAND_INPUT_BYTES = 4_096`). Pinned by `remote_350_rate_limiter_caps_bursts`.
10. The remote audit log writes bounded JSONL lines under `0600` permissions, redacts bearer tokens, `#pair=` fragments, and relay secrets, and returns newest entries safely. Pinned by `remote_350_audit_log_redacts_secrets_and_reads_recent`.
11. An end-to-end live loopback WebSocket exchange completes pairing, publishes an encrypted workspace snapshot, enforces permission checks, and delivers a command back to the Operon host bridge over WSS/WS transport without relaying plaintext to the transport hop. Pinned by `remote_350_live_ws_loopback_e2e_pairing_snapshot_and_command`.

## Behaviour

- Outbound-only: Operon never opens an inbound listening port. Enabling Remote connects outbound over TLS (`443`) to `/ws/host/<channel_id>` using `Authorization: Bearer <host_token>` and optional `X-Operon-Relay-Token`.
- Zero-knowledge relay (`relay/`): Deployed on Cloudflare Workers + SQLite-backed Durable Objects (`ChannelRelay`) via `cf` (`cloudflare.config.ts`). Verifies only `SHA-256` hashes (`pairing_gate_hash`, `client_allow_hash`, `host_token_hash`), invalidates pairing gates after single-use consumption or TTL, caps clients at 8 and frames at 64 KiB, closes revoked clients with WebSocket code `4001`, and serves the strict-CSP Mobile PWA plus optional zero-payload VAPID push tickles.
- Settings UI (`SettingsSection::Remote`): Renders relay URL & optional deploy-token fields, enable/disable + Kill Switch controls, permission selector, 300 s QR + `#pair=` URI generator, paired devices list with revoke buttons, and recent redacted audit events, plus a compact status pill in the top bar when active.

## Design

- Isolate cryptographic state (`src/remote/crypto.rs`), wire schema (`src/remote/protocol.rs`), sidecar config (`src/remote/config.rs`), background WebSocket/event loop (`src/remote/bridge.rs`), and settings panel (`src/remote/ui.rs`) behind `src/remote.rs`.
- Re-use existing `OperonApp` session snapshot generation (`agent_snapshot.rs`) and background terminal input dispatch instead of creating direct tmux spawns on the UI frame path; keep draw paths completely free of network and filesystem I/O.
- Implement the relay and PWA in zero-runtime-dependency TypeScript/ESM (`relay/src/`, `relay/public/`) with WebCrypto P-256 + HKDF + AES-GCM matching Rust test vectors (`docs/REMOTE_PROTOCOL.md`). Build `.cloudflare/output/v1` via `@cloudflare/config` + `@cloudflare/build-output-utils` (`relay/scripts/build.mjs`) so deployment works purely with `cf deploy --prebuilt`.

## Policy conformance

| Policy | Applies? | How satisfied |
| --- | --- | --- |
| Local-first default (opt-in telemetry/network) | Yes | Disabled by default (`enabled: false`); zero remote sockets open unless the user explicitly enables Remote Access in Settings → リモート接続 and supplies a relay URL. |
| Sidecar secret file permissions (`0700`/`0600`) | Yes | Host keys, channel credentials, paired allowlists, and redacted audit logs are written atomically with `0700` dir and `0600` file permissions, outside `store.json` and repo files. |
| No secrets in URL query / server logs | Yes | Pairing offers place secrets strictly in URL fragments (`#pair=`); the relay sees only opaque ciphertext and SHA-256 hashes; VAPID notifications carry zero payload. |
| Draw-path isolation (`src/app.rs`, `src/remote/ui.rs`) | Yes | All WebSocket I/O, crypto, and sidecar persistence execute in the dedicated bridge background thread/actions; UI draws cached snapshots/status structs only. |
| High-risk `paused` surfaces (`dependencies`, `unsafe-and-path`) | Yes | User explicitly approved proceeding in chat; pure-Rust permissive crates (`MIT`/`Apache-2.0`/`BSD-3-Clause`) verified in `Cargo.lock`; `src/main.rs` adds zero `unsafe` blocks (`unsafe_blocks` remains 4). |
| `drawing` surface screen approval (`src/app.rs`) | Yes | `./screen.md` specifies SettingsSection::Remote layout, QR card, paired device rows, Emergency Stop pill, and topbar indicator; recorded in `approvals.log`. |

## Flagged concerns

- **Accidental remote exposure on clone/upgrade**: Resolved by keeping `RemoteConfig::default().enabled = false`, ignoring unconfigured relay URLs, failing closed unless both URL validation and active toggle pass, and placing secrets in `#pair=` fragments rather than HTTP queries.
- **Unauthorized control or prompt injection from a compromised device**: Resolved by requiring single-use 300 s `pair_proof` HMAC + mutual ECDSA P-256 signatures, defaulting/supporting `ReadOnly` and `ChatAndApprove` tiers before `FullControl`, allowing per-device revocation (`4001`), and keeping a 1-click Emergency Stop switch in both Settings and the top bar.
- **Cloudflare `cf` CLI packaging without Wrangler**: Resolved via `relay/cloudflare.config.ts` (`defineConfig`, SQLite DO export, `ASSETS` binding) and `relay/scripts/build.mjs` validated cleanly with `DO_NOT_TRACK=1 npx cf deploy --dry-run --prebuilt`.

## Acceptance

- All 11 `remote_350_*` unit and live loopback WebSocket E2E tests pass in `cargo test --locked`.
- `cargo fmt --check`, `cargo clippy --locked -- -D warnings`, `cargo test --locked`, `npm --prefix relay run typecheck`, `npm --prefix relay test`, `npm --prefix relay run build`, `DO_NOT_TRACK=1 npx --prefix relay cf deploy --dry-run --prebuilt`, `bash scripts/check-bands.sh`, `bash scripts/check-approvals.sh`, `bash scripts/check-readiness.sh`, `python3 docs/sdlc/changes/350-mobile-remote-relay/mutations.py`, `bash scripts/check-review.sh --index --all`, and `bash scripts/check-landing.sh` all pass.

## Rejected alternatives

- Tailscale / inbound SSH or local HTTP port listener: rejected because NATs and firewalls in user environments block inbound ports and UDP hole-punching (`Tailscale인 경우 포트문제때문에 이 컴퓨터는 안되는것 같더라고`).
- Hosted centralized SaaS relay with plaintext server routing: rejected because OSS users must be able to self-host without trusting any third-party relay with prompts, secrets, or session outputs.
- Using legacy Wrangler (`wrangler.toml`) for the Cloudflare Worker: rejected per `cf-cli` guidance in favor of `cf` CLI and `cloudflare.config.ts`.
