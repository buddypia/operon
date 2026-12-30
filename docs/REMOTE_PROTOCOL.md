# Operon Remote Protocol (v1)

Operon Remote (`v1`) is an open, zero-knowledge end-to-end encrypted protocol that lets a mobile PWA or companion client inspect and drive local Operon sessions over an untrusted relay using outbound-only TLS/WebSockets (TCP port 443).

- **Default state**: Off. Operon makes zero remote network connections unless the user explicitly enables Remote Access in Settings → リモート接続.
- **Zero-knowledge relay**: The relay forwards opaque ciphertext and verifies only cryptographic gate/allowlist hashes (`SHA-256`). It never receives pairing secrets, ECDH/ECDSA private keys, session plaintext, terminal frames, or prompts.
- **Reference host**: `src/remote/` in this repository.
- **Reference relay & PWA**: `relay/` in this repository (self-hostable on Cloudflare Workers + SQLite-backed Durable Objects via `cf`).

---

## 1. Roles & Transport Topology

| Role | Direction | Endpoint | Auth on HTTP Upgrade |
| --- | --- | --- | --- |
| **Host** (macOS Operon) | Outbound WSS (`443`) | `GET /ws/host/<channel_id>` | `Authorization: Bearer <host_token>` + optional `X-Operon-Relay-Token` |
| **Client** (Mobile PWA) | Outbound WSS (`443`) | `GET /ws/client/<channel_id>?gate=<pairing_gate_hash>` or `?allow=<client_allow_hash>` | Query proof verified by relay (`gate` single-use or `allow` allowlisted) |
| **Relay** (Stateless Edge + DO) | Accepts both | `ChannelRelay` Durable Object keyed by `<channel_id>` | Never sees E2EE keys or decrypted payloads |

### Wire Limits & Caps
- `<channel_id>`: 64 lowercase hex characters (32 random bytes).
- Relay frame ceiling: `MAX_RELAY_FRAME_BYTES = 65_536` bytes UTF-8.
- Connected clients per channel: `MAX_CLIENTS_PER_CHANNEL = 8`.
- Host rate limits: `MAX_CIPHERTEXT_BYTES = 65_536`, `MAX_DECRYPTED_JSON_BYTES = 32_768`, `MAX_COMMAND_INPUT_BYTES = 4_096`, `RATE_LIMIT_BURST = 30`, `RATE_LIMIT_REFILL_PER_SEC = 10`, `MAX_SNAPSHOT_BYTES = 48_000`.
- Remote file transfer caps: `REMOTE_FILE_CHUNK_BYTES = 24_576`, `REMOTE_FILE_TEXT_MAX_BYTES = 524_288` (512 KiB), `REMOTE_FILE_BINARY_MAX_BYTES = 16_777_216` (16 MiB), `REMOTE_SESSION_FILES_LIMIT = 200`, `REMOTE_SESSION_FILES_MAX_BYTES = 32_768`.

---

## 2. Cryptographic Primitives & Pre-Shared Identifiers

| Primitive | Choice |
| --- | --- |
| Key Agreement | ECDH over NIST P-256 (`p256` / WebCrypto `"ECDH"`, uncompressed 65-byte SEC1 `0x04 \|\| X \|\| Y`) |
| Peer Signatures | ECDSA over NIST P-256 with SHA-256 (`raw` IEEE P1363 64-byte `(r \|\| s)` on wire) |
| Key Derivation | HKDF-SHA256 |
| Pairing MAC | HMAC-SHA256 |
| AEAD Encryption | AES-256-GCM (12-byte nonce, 16-byte authentication tag appended) |

### Domain-Separated Public Relay Hashes
The relay stores/validates hashes, never raw secrets or raw identity keys:

```text
pairing_gate_hash = hex(SHA-256("operon-relay-gate-v1:" || pairing_code_32))
client_allow_hash = hex(SHA-256("operon-relay-client-v1:" || client_pub_65))
host_token_hash   = hex(SHA-256(host_token))
```

All byte comparisons for tokens and hashes MUST be constant-time.

---

## 3. Out-of-Band Pairing Link (`#pair=`)

Pairing QR codes and copyable links encode a Base64url (no padding) JSON payload in the **URL fragment** (`#pair=<b64u>`) so HTTP servers, proxies, and CDN logs never see the pairing material:

```text
https://<relay-origin>/#pair=<base64url(JSON)>
```

Payload fields:

```json
{
  "v": 1,
  "relay": "https://relay.example.workers.dev",
  "ch": "<64-hex channel_id>",
  "hp": "<base64url of 65-byte uncompressed host_pub>",
  "pc": "<base64url of 32-byte single-use pairing_code>",
  "hn": "<optional host display label>"
}
```

- Relay URLs MUST use `https://` (`http://` is permitted only for loopback `127.0.0.1`, `localhost`, or `[::1]`) and MUST NOT contain query parameters, fragments, or userinfo credentials.
- Pairing offers are single-use with a `300` second TTL (`PAIRING_TTL_SECS = 300`). Once consumed or expired, the host pushes `control.pairing` (`open: false`) and clears `pairing_gate_hash` on the relay.

---

## 4. 3-Flight Mutual E2EE Handshake

### Flight 1: Client → Host (`hello`)
Client generates ephemeral P-256 ECDH keypair `(client_eph_sk, client_eph_pub_65)` and 32-byte `client_nonce`, signs `(pairing` or `reconnect)` metadata if needed, and sends:

```json
{
  "t": "hello",
  "v": 1,
  "cid": "<uuid>",
  "cpk": "<base64url 65-byte client_pub>",
  "cepk": "<base64url 65-byte client_eph_pub>",
  "cn": "<base64url 32-byte client_nonce>",
  "mode": "pair"
}
```
(`mode` is `"pair"` or `"reconnect"`).

### Flight 2: Host → Client (`server_hello`)
Host checks authorization:
- If `mode == "pair"`: an active single-use pairing offer must exist and not be expired.
- If `mode == "reconnect"`: `(cid, cpk)` must match an unrevoked paired device record.

Host generates ephemeral P-256 ECDH keypair `(host_eph_sk, host_eph_pub_65)` and 32-byte `host_nonce`, computes transcript hash `t1`:

```text
t1 = SHA-256(
  "operon-e2ee-v1\0" ||
  utf8(channel_id) || 0x00 ||
  host_pub_65 ||
  utf8(client_id) || 0x00 ||
  client_pub_65 ||
  client_eph_pub_65 ||
  client_nonce_32 ||
  host_eph_pub_65 ||
  host_nonce_32 ||
  utf8(mode)
)
```

Host signs `t1` with its long-term P-256 signing key (`host_sign_sk`) yielding `hsig` (64-byte IEEE P1363 signature) and replies:

```json
{
  "t": "server_hello",
  "v": 1,
  "hepk": "<base64url 65-byte host_eph_pub>",
  "hn": "<base64url 32-byte host_nonce>",
  "hsig": "<base64url 64-byte ECDSA-P256(host_sign_sk, t1)>"
}
```

### Flight 3: Client → Host (`client_finish`)
Client verifies `hsig` against `host_pub` and `t1`, computes the client finish digest and optional pairing proof:

```text
client_finish_msg = SHA-256("operon-client-finish-v1\0" || t1)
csig              = ECDSA-P256(client_sign_sk, client_finish_msg)   # 64-byte IEEE P1363
pair_proof        = HMAC-SHA256(pairing_code_32, "operon-pair-proof-v1\0" || t1)  # when mode == "pair"
```

And sends:

```json
{
  "t": "client_finish",
  "v": 1,
  "cid": "<uuid>",
  "csig": "<base64url 64-byte csig>",
  "pp": "<base64url 32-byte pair_proof (pair mode only)>"
}
```

Host verifies `csig` against `client_pub` and `client_finish_msg`, and in `"pair"` mode verifies `pair_proof` in constant time against `pairing_code_32`, atomically consuming the single-use pairing code and registering `client_allow_hash` with the relay via `control.allowlist`.

### Directional Session Key Derivation

```text
shared_secret = ECDH-P256(eph_sk, peer_eph_pub)   # 32-byte X coordinate
ikm = shared_secret || pairing_code_32            # when mode == "pair"
ikm = shared_secret                               # when mode == "reconnect"

k_h2c = HKDF-SHA256(ikm=ikm, salt=t1, info="operon-h2c-v1", len=32)
k_c2h = HKDF-SHA256(ikm=ikm, salt=t1, info="operon-c2h-v1", len=32)
```

---

## 5. Encrypted Wire Envelope & Replay Protection

Every encrypted application frame (`"t": "enc"`) carries:

```json
{
  "t": "enc",
  "v": 1,
  "cid": "<client_id>",
  "dir": "h2c",
  "seq": 0,
  "ct": "<base64url(ciphertext || 16-byte tag)>"
}
```

- **Key selection**: `"h2c"` uses `k_h2c` (dir byte `0x01`); `"c2h"` uses `k_c2h` (dir byte `0x02`). Host rejects `"h2c"` incoming frames; client rejects `"c2h"` incoming frames.
- **12-byte AES-GCM Nonce**:
  - Byte `0`: direction tag (`0x01` for `"h2c"`, `0x02` for `"c2h"`)
  - Bytes `1..3`: `0x00, 0x00, 0x00`
  - Bytes `4..11`: big-endian `u64(seq)`
- **Associated Data (AAD)**:
  - `utf8("operon-v1:" || dir || ":" || channel_id || ":" || decimal(seq))`
- **Monotonic replay guard**: Receivers track `next_rx_seq` starting at `0` and reject any frame where `seq < next_rx_seq`, advancing `next_rx_seq = seq + 1` only after AES-GCM tag verification succeeds.

---

## 6. Relay Control Frames & Encrypted App Messages

### Host ↔ Relay Control Frames (Metadata Only)
Sent plaintext ONLY between authenticated Host WS (`/ws/host/:ch`) and its `ChannelRelay` DO:
- `control.pairing`: `{ t: "control.pairing", open: bool, gateHash?: hex64, expiresAtEpochSec?: u64 }`
- `control.allowlist`: `{ t: "control.allowlist", allowHashes: hex64[] }` (relay closes evicted clients with WebSocket close code `4001`, `"Client access revoked"`)
- `disconnect_peer`: `{ type: "disconnect_peer", peer_id }` (relay closes that client with `4001`, `"Disconnected by host"`). The host sends it when it quits, when remote access is switched off, when a frame fails its checks, and for a client it holds no session keys for, so a client MUST NOT read close code `4001` alone as revocation: only the `"Client access revoked"` reason, or a decrypted `revoked` event whose `reason` is `"revoked"`, ends the pairing. Anything else is a disconnect to reconnect from.
- `control.push_notify`: `{ t: "control.push_notify", kind: "approval" | "error" | "completed" }` (triggers empty zero-payload VAPID Web Push tickles, cooldown `15s`)

### Keeping a Connection (change 404)
Cloudflare closes a WebSocket nothing passes over for about 300 seconds, and a network that changes closes nothing at all: the side that was dropped sees an open, silent connection. Each side therefore finds out for itself.

- **Host → relay**: after 25 seconds with nothing received the host sends a WebSocket ping, which Cloudflare answers without waking the Durable Object. 15 seconds without an answer, a write that takes 10 seconds, or 15 seconds to connect and finish the handshake end the connection, and the host connects again. The delay between attempts doubles from 1 to 30 seconds and starts over only after a connection that held for 30.
- **Client → host**: a client gives the host 20 seconds to answer the handshake with `welcome`. After 25 seconds with nothing received, and whenever it returns to the foreground, it sends the encrypted `ping` and expects `pong` within 10.
- **A new host connection** replaces the one before (`4000`, `"Replaced by new host connection"`) and closes every client with `1012`, `"Host reconnected"`: their session keys belong to the connection that ended. `1012` is a disconnect to reconnect from.
- The host MUST NOT follow an HTTP redirect when it connects: the request carries its bearer token.

### Decrypted Host → Client Messages (`dir: "h2c"`)
- `snapshot`: `{ kind: "snapshot", mode, hostName, sessions, selectedSessionId?, terminal?: { sessionId, text, cols, rows, waitingReason? } }`. Its JSON stays within `MAX_SNAPSHOT_BYTES` so that the encrypted frame passes the relay's limit. Projects and groups are always complete; when the sessions do not all fit, the host leaves out ended ones (`lost`, `failed`) before running ones, archived before open, and oldest first.
- `terminal_delta`: `{ kind: "terminal_delta", sessionId, text, cols, rows, waitingReason? }`
- `ack`: `{ kind: "ack", id, ok, message? }`
- `mode_changed`: `{ kind: "mode_changed", mode }`
- `audit_notice`: `{ kind: "audit_notice", event }`

### Decrypted Client → Host Messages (`dir: "c2h"`)
- `select_session`: `{ id, kind: "select_session", sessionId }` (`ReadOnly`+)
- `refresh_snapshot`: `{ id, kind: "refresh_snapshot" }` (`ReadOnly`+)
- `send_message`: `{ id, kind: "send_message", sessionId, text }` (`ChatAndApprove`+)
- `approve_prompt`: `{ id, kind: "approve_prompt", sessionId, option }` (`ChatAndApprove`+)
- `raw_input`: `{ id, kind: "raw_input", sessionId, key }` (`FullControl` only)

### Workspace Tree & Actions (change 358)
The reference host (`src/remote/protocol.rs`) adds, all optional on the wire:
- Change 407 adds display hints inside the encrypted snapshot. A group may carry a zero-based `position` among top-level groups and standalone projects, excluding 「未分類」. A group or project may carry `appearance` with an optional `rgb` (three sRGB bytes for the dark theme) and at most one of `art` (bundled icon ID), `glyph` (one Phosphor character), or `thumbnail` (base64url of a 36 × 36 PNG re-encoded on the Mac). Never interpret a display hint as a file path. Unknown or missing marks use a default icon.
- Open sessions follow the Mac's tab order and may have `pinned: true` or `unread: true`. Missing flags default to false. The host enforces pins when archiving, including for older clients. Within the 48,000-byte snapshot budget the host fits session records first, then flags, group positions, colours and lightweight bundled marks (`art`/`glyph`/`rgb`), `account_usage`, and finally custom thumbnails. No new command or permission is needed.
- Change 421 adds `snapshot.account_usage` (optional array, fitted inside `MAX_SNAPSHOT_BYTES` strictly after sessions, `pinned`/`unread` flags, group positions, and lightweight `appearances`). Each entry carries `{ id, agent, name, badge?, accent_rgb?, is_api?, plan?, source?, recorded_at?, five_hour?, seven_day?, buckets?, limit_reached?, extra_usage?, credits?, api_cost_milli_usd?, active_sessions?, active_tokens?, active_cost_milli_usd?, provider_tokens?, reports_usage?, has_alternative?, telemetry_hint? }`. Percentages are integer tenths (`used_tenths: 0..1000`), currency values are integer millidollars (`milli_usd`), and timestamps are epoch seconds (`recorded_at`, `resets_at`). Local folder paths, user status-line paths, and API key environment variable names are never sent (`telemetry_hint` is `"statusline_user_owned"` or `"hooks_disabled"`).
- `refresh_usage`: `{ type: "refresh_usage", request_id }` (`ReadOnly`+) asks the Mac host to clear its plan-usage poll throttle and re-read usage on the next frame (and triggers model discovery if any installed agent has no cached models yet). Older hosts that do not recognize it reply `command_result` with `code: "UNREADABLE_COMMAND"`.
- `refresh_models`: `{ type: "refresh_models", request_id }` (`ReadOnly`+) asks the Mac host to re-run CLI model discovery in parallel across installed agents and push an updated snapshot when results change. `snapshot.launch_models` entries carry `{ id, label, detail?, group?, cli_default? }`.
- `snapshot.groups`: `[{ id, name, projects: [project_id…] }]` in the session column's order; `snapshot.projects` are listed in column order and carry `unsorted: true` for the 「未分類」 project; `snapshot.sessions` carry `archived: true` when the session's workspace tab is closed on the Mac host; `snapshot.launch_choices`: the launch choices the host can start now (`terminal`, `claude`, `codex`, `gemini`, `opencode`, `grok`).
- `create_session`: `{ type, request_id, project_id, agent }`, `create_group`: `{ type, request_id, name }`, `add_project`: `{ type, request_id, path, group_id? }` (`path` absolute or `~/`), `set_session_archived`: `{ type, request_id, session_id, archived }` (closes or reopens the Mac workspace tab without stopping tmux), `stop_session`: `{ type, request_id, session_id }`, `restart_session`: `{ type, request_id, session_id }`, `rename_session`: `{ type, request_id, session_id, name }` (change 434; the name is trimmed, control characters become spaces, it is cut at 80 characters, and an empty one is refused). `FullControl` only. The host window carries them out and answers with `command_result`, whose optional `created_id` names what was created.
- `send_raw_input.data` is read as what a terminal writes to its pane: CSI/SS3 cursor, editing and function keys (with xterm modifiers, e.g. `ESC[1;5C` = Ctrl+Right), CSI-u Shift+Enter (`ESC[13;2u` → `C-j`, newline without submit), control characters (`0x01`–`0x1a` = Ctrl+A–Z), `ESC` + printable (Meta), CR/LF (Enter), DEL/BS (Backspace); printable text is typed literally. An optional `paste: true` flag (default `false`, change 420) instructs the host to strip paste-end escape sequences (`ESC[201~` / `U+009B 201~`) and deliver `data` as a single tmux bracketed paste instead of converting newlines into Enter key presses. Older hosts ignore the flag and older clients omit it.
- **Agent Digest & Waiting Inbox**:
  - `terminal_frame` carries an optional `digest`: `{ messages: [{ role, text }], pending_prompt?: { title, detail?, options: [{ index, label, selected?, action }] }, activity_line?, waiting_summary? }`, an optional `alternate_screen: bool` (omitted when `false`) indicating whether the pane is on tmux's alternate screen, and optional scrollback metadata (`has_more_history: bool` omitted when `false`, `omitted_lines?: u32`, `total_lines?: u32`). Host terminal output trims trailing blank lines (including ANSI-only blank lines), extracts `digest` from up to 128 KiB of the redacted capture before tail truncation, snaps tail truncation to line boundaries within the JSON frame budget, and keeps the full encoded `terminal_frame` within `MAX_SNAPSHOT_BYTES`.
  - `get_terminal_history`: `{ type, request_id, session_id, before_line }` (`ReadOnly`+). Returns `terminal_history`: `{ request_id, session_id, output, has_more, omitted_lines, total_lines }` containing older normal-screen scrollback above `before_line` lines from the bottom of the trimmed capture.
  - `scroll_terminal`: `{ type, request_id, session_id, lines }` (`ChatAndApprove`+). Forwards `lines` wheel notches (positive scrolls up toward older output, negative scrolls down; clamped to `-50..=50` and sent in `TERMINAL_WHEEL_MAX_NOTCHES` chunks) when the pane is on the alternate screen; on normal screens it is a no-op.
  - `get_waiting_inbox` (`ReadOnly`+) requests, and `waiting_inbox` pushes, `{ request_id?, items: [{ session_id, project_id, project_name, session_name, agent, state, summary?, pending_prompt? }] }` across all open (non-archived) waiting sessions.
  - `send_approval.action` (`ChatAndApprove`+) accepts `approve`, `deny`, `enter`, `escape`, `ctrl_c`, `up`, `down`, `tab`, `back_tab`, `space`, and `digit_1`..`digit_4` so numbered CLI approval prompts, Space selection toggles, and mode toggles work without requiring `FullControl`. The host reads the screen when the action arrives (change 396): `digit_N`, `approve` and `deny` move the list's cursor to option N, to the option that says yes this once, or to the one that says no, and press Enter; `y` / `n` + Enter is sent only when no list is open. A question whose choices the host cannot count (OpenCode's `Allow once   Always allow   Reject`, the servers Claude Code finds in a folder) is a list as well (change 433): `deny` presses Escape. A `(y/n)` in the command that a CLI asks about is not the question. An option that is no longer on screen, or a list with no plain yes, answers `command_result` with `ok: false` and presses nothing. So does `deny` where Escape confirms (Codex's offer of a newer model), and so do `approve`, `deny` and `digit_N` while a draft in Claude Code's input box holds the question back: the keys would go into the draft.
  - A command the host cannot read answers `command_result` with `code: "UNREADABLE_COMMAND"` and is audited by its type alone.
  - **Host-side Secret Redaction**: enabled by default (`redact_secrets: true`). High-confidence API keys, JWTs, bearer tokens, PEM private keys, and sensitive `KEY=VALUE` assignments are replaced with `[REDACTED]` on the Mac host before encryption and transmission.
- **Remote File Browsing (`ReadOnly`+)**:
  - `list_session_files`: `{ type: "list_session_files", request_id, session_id, query? }` (`ReadOnly`+) scans the session's canonical workspace folder, filters out sensitive paths, optionally filters case-insensitively by `query`, and returns `session_files`: `{ type: "session_files", request_id, session_id, files: [{ path, file_kind, size_bytes? }], truncated? }` capped at `REMOTE_SESSION_FILES_LIMIT` (`200`) entries and `REMOTE_SESSION_FILES_MAX_BYTES` (`32_768` bytes).
  - `read_remote_file`: `{ type: "read_remote_file", request_id, session_id, path, offset?, max_bytes? }` (`ReadOnly`+) resolves `path` (`file://` prefix stripped; relative, `~/`, absolute, or unique bare filename inside the session workspace) and returns `remote_file_chunk`: `{ type: "remote_file_chunk", request_id, session_id, path, name, file_kind, mime_type, total_bytes, offset, next_offset?, is_text, text?, data_b64?, truncated? }`. Text files (`<= 512 KiB`, UTF-8) are redacted via `redact_remote_secrets` when enabled and sliced on UTF-8 boundaries into `text` (`is_text: true`); binary files (`<= 16 MiB`, images/audio/video/PDF/other) return Base64 chunks in `data_b64` (`is_text: false`). Both shrink chunk sizes as needed so the serialized event stays within `REMOTE_MAX_SNAPSHOT_BYTES` (`48_000` bytes) and `MAX_RELAY_FRAME_BYTES` (`65_536` bytes).
  - **Containment & Sensitive-File Rules**: Session folders blocked by `is_blocked_remote_project_path` are rejected; paths containing NUL bytes or `..` segments, symlinks resolving outside the canonical session workspace root, and macOS-protected folders outside the workspace root are denied with `FORBIDDEN_PATH`. Sensitive directories, filenames, and extensions (`.git`, `.ssh`, `.aws`, `.gnupg`, `.kube`, `.docker`, `.env`, `.env.*`, `.npmrc`, `.pypirc`, `.netrc`, `id_rsa*`, `id_ed25519*`, `credentials*`, `*.pem`, `*.key`, `*.p12`, `*.pfx`) are omitted from `session_files` and rejected with `FORBIDDEN_PATH` by `read_remote_file`. Initial reads (`offset == 0`) and denials are recorded in the Mac host audit log.

### Host Permission Modes
1. **`ReadOnly`**: Allows read-only commands (`get_snapshot`, `get_session_detail`, `subscribe_terminal`, `unsubscribe_terminal`, `get_waiting_inbox`, `refresh_usage`, `list_session_files`, `read_remote_file`, `ping`, plus legacy `select_session` / `refresh_snapshot`); rejects all mutations (`send_prompt`, `send_approval`, `scroll_terminal`, `send_raw_input`, `resize_terminal`, workspace actions).
2. **`ChatAndApprove`**: Adds `send_prompt` / `send_message`, `send_approval` / `approve_prompt` (dispatched onto interactive approval menus via `tmux`), and `scroll_terminal`; rejects `send_raw_input` / `raw_input`, `resize_terminal`, and workspace mutations.
3. **`FullControl`**: Permits all commands including `send_raw_input` / `raw_input`, `resize_terminal`, and workspace actions (`create_session`, `create_group`, `add_project`, `set_session_archived`, `stop_session`, `restart_session`, `rename_session`).

---

## 7. Deterministic Cross-Language Test Vectors (`v1`)

All host (`src/tests.rs::remote_350_e2ee_cross_language_test_vectors`) and WebCrypto PWA (`relay/tests/crypto.test.mjs`) implementations MUST match every value below byte-for-byte.

### Inputs
- `channel_id`: `"0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef"`
- `client_id`: `"00112233-4455-6677-8899-aabbccddeeff"`
- `mode`: `"pair"`
- `host_sign_sk`: 32 bytes of `0x11`
- `client_sign_sk`: 32 bytes of `0x22`
- `host_eph_sk`: 32 bytes of `0x33`
- `client_eph_sk`: 32 bytes of `0x44`
- `host_nonce`: 32 bytes of `0x55`
- `client_nonce`: 32 bytes of `0x66`
- `pairing_code`: 32 bytes of `0x77`

### Derived Keys & Hashes (hex)
- `host_pub` (65 B): `"040217e617f0b6443928278f96999e69a23a4f2c152bdf6d6cdf66e5b80282d4ed194a7debcb97712d2dda3ca85aa8765a56f45fc758599652f2897c65306e5794"`
- `client_pub` (65 B): `"04d65a93977caa3d1b081852ff57a79e465f1660577304baead505dd3a48589cf350185e895372df6221ea3a137557e473fddb6755f05bd507c3c533fce9c91285"`
- `host_eph_pub` (65 B): `"0451a7580833898ea1b183cbd7350a4099078c6ef1c1e18e970cd7683035f25e7d0110522712b0b5a7cff081685486984a94e6831edac46e7360fa9d834a7a81a1"`
- `client_eph_pub` (65 B): `"045b36890dacbd7c9a96bb74a1ee28b3d2d75b72e09a20ef25cf8e6fd8a9f0350d0e14bed8d4682a34d83538bdff5b96e89a6666ec0db5745d02fa1210072df75a"`
- `pairing_gate_hash`: `"455be2f17e994f8bc4db05eea47c11171c008b96add71e99816f66a7f2db1de6"`
- `client_allow_hash`: `"0e3a51fa29447398bc5a4fdc8c606e24827209747aefbb0d59bcfc836f5e6eb2"`
- `shared_secret`: `"5238f9f956812e75918895390fa057a2063aa66d4d5eefbe6ecdcf78342d2922"`
- `t1`: `"2462eafcbfe7930e4db9a17d4a4d9b2f4482892c93505850ab47a6d22ff0b52d"`
- `client_finish_msg`: `"f159c99a9a56a3b448809d949761a6cbd2468cbbfd3104f7c28034c95f01af85"`
- `pair_proof`: `"8e96e864bb79cd23e9ea98201f1945fbfe86525c83371ffc3be8283959c6fa42"`
- `k_h2c`: `"63b3102d2ec02398b06b9c6333d8a3a6db49215866eebca0fce860ee2e887851"`
- `k_c2h`: `"f4c1f8ebc1edffd6b747c5ddd5cd10fe9984e4dd21f07de4145a11cd1a6224df"`

### AEAD Vector (`dir = "h2c"`, `seq = 0`)
- Plaintext (16 bytes UTF-8): `"operon-vector-v1"`
- Nonce (12 bytes hex): `010000000000000000000000`
- AAD: `"operon-v1:h2c:0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef:0"`
- Output `ciphertext || tag` (hex): `"aff3424467db0c0c329a53cd95ac5804c0eac9bd7fe0093b09c987931639231c"`

---

## 8. Optional Owner Authentication Gate (`v1`)

To protect personal self-hosted deployments from public access to the PWA or relay routes while preserving OSS zero-config defaults (`mode: "open"` when no `SITE_AUTH_*` secrets exist):

- **Lock / Misconfiguration fail-closed**: `SITE_AUTH_LOCKED=true` or invalid/partial `SITE_AUTH_*` returns `503` on all UI/API routes and `403` on `/ws/host/*`.
- **Owner Login Gate (`SITE_AUTH_PASSWORD_HASH` + `SITE_AUTH_SESSION_SECRET`)**:
  - Password verification uses PBKDF2-SHA256 (`>= 100,000` iterations) with 16-byte random salt and constant-time digest check.
  - Durable Object `__auth_gate__` tracks per-IP (max 5 failures / 15m) and global (max 20 failures / 15m) rate limits returning `429` + `Retry-After`.
  - Browsers receive `HttpOnly; Secure; SameSite=Strict` `__Host-operon_session` HMAC-SHA256 session cookies (`Cache-Control: no-store`); native mobile clients sending `X-Operon-Client: native` also receive a bearer `sessionToken` for `Authorization: Bearer <token>`.
  - While owner authentication is active, `/ws/host/:channelId` fails closed (`403`) unless `RELAY_DEPLOY_TOKEN` is configured and matched via `X-Operon-Relay-Token`.

### Security Hardening (change 424)
- **Relay**: `undici` is overridden to `>=8.14.1`; `MAX_PBKDF2_ITERATIONS` matches Cloudflare Workers' `100_000` limit (higher values fail closed as `503`); login and push subscribe enforce same-origin/`Sec-Fetch-Site` checks, `application/json`, and `4_096`-byte body limits (`1_024`-char password ceiling); `POST /api/auth/logout` revokes the session `jti` inside `__auth_gate__` (capped at `512` live entries); `X-Operon-Relay-Token` comparison hashes both sides with SHA-256 before constant-time equality; `/ws/client/:channelId` blocks cross-origin browser upgrades (CSWSH); CSP narrows `connect-src` to `'self'` plus the request host WebSocket origin; `/login` redirects carry security headers and `no-store`; Web Push endpoints must match trusted push service domains over HTTPS port 443 with no credentials/IP literals, subscriptions are sanitized to whitelisted fields, and `sendPushTickle` uses `redirect: "error"` with a timeout; `relay_policy` caps `allowed_client_hashes` at `64` and disconnects lingering `pairedViaGate` sockets when both the allowlist and pairing gate are cleared.
- **iOS client**: `RelayAuthClient` and the WebSocket transport use an ephemeral `URLSession` (no disk cache, cookie storage, or credential storage) with `RelayNoRedirectDelegate` refusing HTTP redirects, validated relay origins (no paths, credentials, query/fragment, control chars, or length > 512), a `8_192`-byte pairing URI ceiling, a `1_024`-char login password ceiling, and a `65_536`-byte WebSocket message cap. Keychain items use `kSecAttrAccessibleWhenUnlockedThisDeviceOnly` with atomic update-or-add writes; the biometric lock flag lives in Keychain (migrating legacy `UserDefaults`), sheets cannot open while locked, backgrounding while locked disconnects the socket, and disabling the lock requires device owner authentication.
- **Mac host**: `handle_peer_frame` rejects `hello` on an established peer, expires/caps pending handshakes (`30s` TTL, max `16`), decrypts and authenticates envelopes before rate limiting, and enforces `MAX_DECRYPTED_JSON_BYTES = 32_768`. Remote `AddProject` blocks `/` and sensitive system/credential directories (including symlink targets) while allowing macOS `/var/folders` temp paths. Host-side `redact_remote_secrets` additionally masks AWS `ASIA` STS keys, modern AI/SaaS token prefixes (`sk-or-`, `gsk_`, `pplx-`, `xai-`, `xoxe-`, `dop_v1_`, `sbp_`), and passwords inside URL userinfo.
