# Operon Remote Protocol (v1)

Operon Remote (`v1`) is an open, zero-knowledge end-to-end encrypted protocol that lets a mobile PWA or companion client inspect and drive local Operon sessions over an untrusted relay using outbound-only TLS/WebSockets (TCP port 443).

- **Default state**: Off. Operon connects to no relay unless the user explicitly enables remote access in Settings → Remote access.
- **Zero-knowledge relay**: The relay forwards opaque ciphertext and verifies only cryptographic gate/allowlist hashes (`SHA-256`). It never receives pairing secrets, ECDH/ECDSA private keys, session plaintext, terminal frames, or prompts.
- **Reference host**: `src/remote/` in this repository.
- **Reference relay & PWA**: `relay/` in this repository (self-hostable on Cloudflare Workers + SQLite-backed Durable Objects via `cf`).

---

## 1. Roles & Transport Topology

| Role | Direction | Endpoint | Auth on HTTP Upgrade |
| --- | --- | --- | --- |
| **Host** (macOS Operon) | Outbound WSS (`443`) | `GET /ws/host/<channel_id>` | `Authorization: Bearer <host_token>` + optional `X-Operon-Relay-Token` |
| **Client** (Mobile PWA, iPhone and iPad app) | Outbound WSS (`443`) | `GET /ws/client/<channel_id>?gate=<pairing_gate_hash>` or `?allow=<client_allow_hash>` | Query proof verified by relay (`gate` single-use or `allow` allowlisted) |
| **Relay** (Stateless Edge + DO) | Accepts both | `ChannelRelay` Durable Object keyed by `<channel_id>` | Never sees E2EE keys or decrypted payloads |

### Wire Limits & Caps
- `<channel_id>`: 64 lowercase hex characters (32 random bytes).
- Relay frame ceiling: `MAX_RELAY_FRAME_BYTES = 65_536` bytes UTF-8. A client is closed for a larger frame (`1009`), one that is not JSON (`1003`), or a `type` other than `hello` or `enc` (`1008`); the host's larger frame answers `relay_error` `FRAME_TOO_LARGE`.
- Connected clients per channel: `MAX_CLIENTS_PER_CHANNEL = 8`. A client upgrade over it gets `429`, and `503` while no host is connected.
- Host limits: `REMOTE_MAX_FRAME_BYTES = 65_536`, `MAX_DECRYPTED_JSON_BYTES = 32_768`, `REMOTE_MAX_PROMPT_BYTES = 16_384`, `REMOTE_MAX_RAW_BYTES = 4_096`, `REMOTE_MAX_TAIL_LINES = 400`, `REMOTE_MAX_SNAPSHOT_BYTES = 48_000`; per-client rate limit burst 60, refill 30 per second (`PeerRateLimiter`).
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
host_token_hash   = hex(SHA-256("operon-host-auth-v1:" || host_token))
```

The relay keeps the `host_token_hash` of a channel's first host connection and refuses any other token with `403`.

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
- Pairing offers are single-use with a `300` second TTL (`PAIRING_TTL_SECONDS = 300`). Once consumed or expired, the host sends `relay_policy` with `pairing_gate_hash: null`, which clears the gate on the relay.

---

## 4. 3-Flight Mutual E2EE Handshake

### Flight 1: Client → Host (`hello`)
Client generates ephemeral P-256 ECDH keypair `(client_eph_sk, client_eph_pub_65)` and 32-byte `client_nonce`, and sends (unsigned):

```json
{
  "type": "hello",
  "v": 1,
  "client_id": "<uuid>",
  "client_pub": "<base64url 65-byte client_pub>",
  "client_eph_pub": "<base64url 65-byte client_eph_pub>",
  "client_nonce": "<base64url 32-byte client_nonce>",
  "mode": "pair",
  "device_name": "<optional>",
  "resume": true
}
```
(`mode` is `"pair"` or `"session"`; `resume` is optional, see [Resume Secret](#resume-secret-change-459)).

### Flight 2: Host → Client (`server_hello`)
Host checks authorization:
- If `mode == "pair"`: an active single-use pairing offer must exist and not be expired.
- If `mode == "session"`: `(client_id, client_pub)` must match an unrevoked paired device record, and `resume` must be `true` exactly when that record holds a resume secret.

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

Host signs `t1` with its long-term P-256 signing key (`host_sign_sk`) yielding `host_sig` (64-byte IEEE P1363 signature) and replies:

```json
{
  "type": "server_hello",
  "host_eph_pub": "<base64url 65-byte host_eph_pub>",
  "host_nonce": "<base64url 32-byte host_nonce>",
  "host_sig": "<base64url 64-byte ECDSA-P256(host_sign_sk, t1)>",
  "resume": true
}
```
(`resume` is present only in `"pair"` mode, when the client offered it and the host keeps its half).

The host keeps at most `16` unfinished handshakes, each for `30` seconds.

### Flight 3: Client → Host (client finish)
Client verifies `host_sig` against `host_pub` and `t1`, derives the session keys (below), and computes the client finish digest and optional pairing proof:

```text
client_finish_msg = SHA-256("operon-client-finish-v1\0" || t1)
client_sig        = ECDSA-P256(client_sign_sk, client_finish_msg)   # 64-byte IEEE P1363
pair_proof        = HMAC-SHA256(pairing_code_32, "operon-pair-proof-v1\0" || t1)  # when mode == "pair"
```

And sends an ordinary client-to-host envelope (section 5) with `seq = 0`, whose plaintext is:

```json
{
  "client_sig": "<base64url 64-byte client_sig>",
  "pair_proof": "<base64url 32-byte pair_proof (pair mode only, else null or absent)>",
  "device_name": "<optional>",
  "resume": true
}
```
(`resume` is present only in `"pair"` mode from a client that offered it: whether it saw the host agree).

Host verifies `client_sig` against `client_pub` and `client_finish_msg`, and in `"pair"` mode verifies `pair_proof` in constant time against `pairing_code_32`, atomically consuming the single-use pairing code and registering `client_allow_hash` with the relay via `relay_policy`. It then sends `welcome`, `snapshot` and, when an open session is `waiting` or `blocked`, `waiting_inbox`. `device_name` is cut to 64 characters; the finish's replaces the hello's, and without either it is `"Mobile Device"`.

A `client_id` that is already registered may pair again only with the same `client_pub`, through a valid pairing offer. The new record replaces the old one, also after a revocation. Under another `client_pub` the host refuses it.

### Directional Session Key Derivation

```text
shared_secret = ECDH-P256(eph_sk, peer_eph_pub)   # 32-byte X coordinate
ikm = shared_secret || pairing_code_32            # when mode == "pair"
ikm = shared_secret || resume_mix                 # when mode == "session", with a resume secret
ikm = shared_secret                               # when mode == "session", without one

k_h2c = HKDF-SHA256(ikm=ikm, salt=t1, info="operon-h2c-v1", len=32)
k_c2h = HKDF-SHA256(ikm=ikm, salt=t1, info="operon-c2h-v1", len=32)
```

### Resume Secret (change 459)

A pairing leaves a 32-byte secret on both sides, and every later session of that device mixes it into its keys:

```text
resume_secret = HKDF-SHA256(ikm=shared_secret || pairing_code_32, salt=t1, info="operon-resume-v1", len=32)  # t1, shared_secret of the pairing
resume_mix    = HMAC-SHA256(resume_secret, "operon-resume-mix-v1\0" || t1)                                    # t1 of the session
```

**What it is for.** The pairing code reaches the phone through the QR code, not through the relay. Someone who records the traffic and can one day break P-256 ECDH still lacks that input, so the recorded sessions stay closed, as the recorded pairing already did.

**What it does not do.** Signatures stay ECDSA P-256. Whoever gets hold of the stored secret itself (on the Mac or on the phone) and can break the key exchange reads that device's sessions; the secret is fixed until the next pairing. It does not protect the connection to the relay, which is ordinary TLS.

**Negotiation.** `resume` is optional everywhere and `v` stays `1`; a side that does not know the field ignores it.

| Client | Host | Result |
| --- | --- | --- |
| offers `resume` when pairing | answers `resume` | both keep the secret; sessions need it from then on |
| offers `resume` when pairing | older, no answer | no secret; sessions work as before |
| older, no offer | any | no secret; sessions work as before |

**No downgrade.** The two hello flags are not signed, so the host checks them against what it can trust:

- Pairing: the encrypted client finish repeats what the client saw. The host refuses unless it is `true` when the hello offered `resume`, and absent when it did not.
- Session: the host's own record decides. A hello without `resume` from a device that has a secret is refused, and so is one with `resume` from a device that has none; neither falls back.

**Moving a device over.** A device paired before this change keeps connecting with the older keys. Scanning a new QR code gives it a secret. The same step repairs a pairing whose two sides no longer agree, for example after one of them was restored from a backup. It needs a Mac with this change: an older one cannot connect a device that holds a secret, and refuses to pair a registered `client_id` again.

**Storage.** Mac: `resume_secret` of the device in `remote/settings.json` (mode `0600`), redacted in `Debug`. iPhone and iPad: the paired-host item in the Keychain. Web client: a non-extractable HMAC `CryptoKey` in IndexedDB.

---

## 5. Encrypted Wire Envelope & Replay Protection

Every encrypted frame carries:

```json
{
  "type": "enc",
  "seq": 0,
  "ct": "<base64url(ciphertext || 16-byte tag)>"
}
```

The direction and `channel_id` are not on the wire: they enter only the nonce and the AAD.

- **Key selection**: the host encrypts with `k_h2c` (`"h2c"`, dir byte `0x01`) and decrypts with `k_c2h` (`"c2h"`, dir byte `0x02`); the client does the reverse, so a frame reflected back to its sender fails verification.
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
Sent in plaintext between the authenticated Host WS (`/ws/host/:ch`) and its `ChannelRelay` DO, tagged by `type`; the one a client also receives is `relay_error` `HOST_OFFLINE` (below):
- `relay_policy`: `{ type: "relay_policy", pairing_gate_hash: hex64 | null, pairing_open_until: u64, allowed_client_hashes: hex64[] }` (relay closes evicted clients with WebSocket close code `4001`, `"Client access revoked"`)
- `disconnect_peer`: `{ type: "disconnect_peer", peer_id }` (relay closes that client with `4001`, `"Disconnected by host"`). The host sends it when it quits, when remote access is switched off, when a frame fails its checks, and for a client it holds no session keys for, so a client MUST NOT read close code `4001` alone as revocation: only the `"Client access revoked"` reason, or a decrypted `revoked` event whose `reason` is `"revoked"`, ends the pairing. Anything else is a disconnect to reconnect from.
- `peer_frame`: `{ type: "peer_frame", peer_id, frame }`, both directions: `frame` is a handshake message or an encrypted envelope.
- Relay to host: `peer_connected` `{ peer_id }`, `peer_disconnected` `{ peer_id }`, `relay_error` `{ code, message }`.
- `push_wakeup`: `{ type: "push_wakeup", waiting_count }` (sent when the number of sessions that need you rises; the relay sends empty zero-payload VAPID Web Push tickles, cooldown `15s`). The reference host sends `{ type: "push_wakeup", waiting_count }` for the same, whenever a session begins to wait, also when their number stays the same (change 440)

### Keeping a Connection (change 404)
Cloudflare closes a WebSocket nothing passes over for about 300 seconds, and a network that changes closes nothing at all: the side that was dropped sees an open, silent connection. Each side therefore finds out for itself.

- **Host → relay**: after 25 seconds with nothing received the host sends a WebSocket ping, which Cloudflare answers without waking the Durable Object. 15 seconds without an answer, a write that takes 10 seconds, or 15 seconds to connect and finish the handshake end the connection, and the host connects again. The delay between attempts doubles from 1 to 30 seconds and starts over only after a connection that held for 30.
- **Client → host**: a client gives the host 20 seconds to answer the handshake with `welcome`. After 25 seconds with nothing received, and whenever it returns to the foreground, it sends the encrypted `ping` and expects `pong` within 10.
- **A new host connection** replaces the one before (`4000`, `"Replaced by new host connection"`) and closes every client with `1012`, `"Host reconnected"`: their session keys belong to the connection that ended. `1012` is a disconnect to reconnect from.
- **A host that goes away** closes every client with `1001`, `"Host disconnected"`. A frame a client sends with no host there answers `relay_error` `HOST_OFFLINE` and closes with `1013`.
- The host MUST NOT follow an HTTP redirect when it connects: the request carries its bearer token.

### Decrypted Host → Client Messages (`h2c`)
Every message is tagged by `type`.
- `welcome`: `{ host_id, host_name, permission_mode, protocol_version }`. `permission_mode` is `read_only`, `chat_and_approve` or `full_control`.
- `snapshot`: `{ request_id?, permission_mode, projects, sessions, groups, launch_choices, launch_models?, account_usage? }`, where a session is `{ id, project_id, name, agent, branch, state, working_since?, context_percent?, archived?, pinned?, unread? }` and `state` is `starting`, `working`, `waiting`, `idle`, `not-started`, `running`, `blocked`, `ready`, `queued`, `stopping`, `failed`, `lost` or `checking`. Its JSON stays within `REMOTE_MAX_SNAPSHOT_BYTES` so that the encrypted frame passes the relay's limit. Projects and groups are always complete; when the sessions do not all fit, the host leaves out ended ones (`lost`, `failed`) before running ones, archived before open, and oldest first.
- `session_detail`: `{ request_id, session_id, preview?: { user?, assistant? }, tail, diff_summary? }`
- `terminal_frame`: `{ session_id, fingerprint, output, cursor?, digest?, alternate_screen?, has_more_history?, omitted_lines?, total_lines? }`. `output` and `tail` keep the pane's colour escape sequences.
- `terminal_history`, `waiting_inbox`, `session_files` and `remote_file_chunk`: see below.
- `command_result`: `{ request_id, ok, code?, message?, created_id? }`. `code` is `PERMISSION_DENIED`, `SESSION_NOT_FOUND`, `INVALID_INPUT`, `EXECUTION_FAILED`, `UNREADABLE_COMMAND`, `RATE_LIMITED` (with an empty `request_id`), `NOT_FOUND`, `FORBIDDEN_PATH` or `FILE_TOO_LARGE`.
- `pong`: `{ ts }`
- `revoked`: `{ reason }`: `revoked`, `host_shutdown`, `kill_switch`, `disabled` or `relay_reconfigured`. Only `revoked` ends the pairing.

### Decrypted Client → Host Messages (`c2h`)
Every command but `ping` carries a `request_id`.
- `get_snapshot`: `{ type, request_id }` (`ReadOnly`+)
- `get_session_detail`: `{ type, request_id, session_id, tail_lines? }` (`ReadOnly`+); `tail_lines` defaults to 120 and is capped at `REMOTE_MAX_TAIL_LINES`.
- `subscribe_terminal` / `unsubscribe_terminal`: `{ type, request_id, session_id }` (`ReadOnly`+)
- `send_prompt`: `{ type, request_id, session_id, text }` (`ChatAndApprove`+), at most `REMOTE_MAX_PROMPT_BYTES`.
- `send_approval`: `{ type, request_id, session_id, action }` (`ChatAndApprove`+)
- `send_raw_input`: `{ type, request_id, session_id, data, paste? }` (`FullControl` only), at most `REMOTE_MAX_RAW_BYTES`.
- `resize_terminal`: `{ type, request_id, session_id, cols, rows }` (`FullControl` only), clamped to 40–300 columns and 10–120 rows.
- `ping`: `{ type, ts }` (`ReadOnly`+)
- The others are under Workspace Tree & Actions and Remote File Browsing.

### Workspace Tree & Actions (change 358)
The reference host (`src/remote/protocol.rs`) adds, all optional on the wire:
- Change 407 adds display hints inside the encrypted snapshot. A group may carry a zero-based `position` among top-level groups and standalone projects, excluding 「未分類」. A group or project may carry `appearance` with an optional `rgb` (three sRGB bytes for the dark theme) and at most one of `art` (bundled icon ID), `glyph` (one Phosphor character), or `thumbnail` (base64url of a 36 × 36 PNG re-encoded on the Mac). Never interpret a display hint as a file path. Unknown or missing marks use a default icon.
- Open sessions follow the Mac's tab order and may have `pinned: true` or `unread: true`. Missing flags default to false. The host enforces pins when archiving, including for older clients. Within the 48,000-byte snapshot budget the host fits session records first, then flags, group positions, colours and lightweight bundled marks (`art`/`glyph`/`rgb`), `account_usage`, and finally custom thumbnails. No new command or permission is needed.
- Change 421 adds `snapshot.account_usage` (optional array, fitted inside `REMOTE_MAX_SNAPSHOT_BYTES` strictly after sessions, `pinned`/`unread` flags, group positions, and lightweight `appearances`). Each entry carries `{ id, agent, name, badge?, accent_rgb?, is_api?, plan?, source?, recorded_at?, five_hour?, seven_day?, buckets?, limit_reached?, extra_usage?, credits?, api_cost_milli_usd?, active_sessions?, active_tokens?, active_cost_milli_usd?, provider_tokens?, reports_usage?, has_alternative?, telemetry_hint? }`. Percentages are integer tenths (`used_tenths: 0..1000`), currency values are integer millidollars (`milli_usd`), and timestamps are epoch seconds (`recorded_at`, `resets_at`). Local folder paths, user status-line paths, and API key environment variable names are never sent (`telemetry_hint` is `"statusline_user_owned"` or `"hooks_disabled"`).
- `refresh_usage`: `{ type: "refresh_usage", request_id }` (`ReadOnly`+) asks the Mac host to clear its plan-usage poll throttle and re-read usage on the next frame (and triggers model discovery if any installed agent has no cached models yet). Older hosts that do not recognize it reply `command_result` with `code: "UNREADABLE_COMMAND"`.
- `refresh_models`: `{ type: "refresh_models", request_id }` (`ReadOnly`+) asks the Mac host to re-run CLI model discovery in parallel across installed agents and push an updated snapshot when results change. `snapshot.launch_models` entries carry `{ id, label, detail?, group?, cli_default? }`.
- `snapshot.groups`: `[{ id, name, projects: [project_id…] }]` in the session column's order; `snapshot.projects` are listed in column order and carry `unsorted: true` for the 「未分類」 project; `snapshot.sessions` carry `archived: true` when the session's workspace tab is closed on the Mac host; `snapshot.launch_choices`: the launch choices the host can start now (`terminal`, `claude`, `codex`, `gemini`, `opencode`, `grok`; `gemini` starts Antigravity).
- `create_session`: `{ type, request_id, project_id, agent, model? }`, `create_group`: `{ type, request_id, name }`, `add_project`: `{ type, request_id, path, group_id? }` (`path` absolute or `~/`; the host refuses `/`, system folders such as `/etc`, `/System`, `/Library` and `/usr`, and credential folders such as `~/.ssh`, `~/.aws` and `~/Library/Keychains`), `set_session_archived`: `{ type, request_id, session_id, archived }` (closes or reopens the Mac workspace tab without stopping tmux), `stop_session`: `{ type, request_id, session_id }`, `restart_session`: `{ type, request_id, session_id }`, `rename_session`: `{ type, request_id, session_id, name }` (change 434; the name is trimmed, control characters become spaces, it is cut at 80 characters, and an empty one is refused). `FullControl` only. The host window carries them out and answers with `command_result`, whose optional `created_id` names what was created.
- `send_raw_input.data` is read as what a terminal writes to its pane: CSI/SS3 cursor, editing and function keys (with xterm modifiers, e.g. `ESC[1;5C` = Ctrl+Right), CSI-u Shift+Enter (`ESC[13;2u` → `C-j`, newline without submit), control characters (`0x01`–`0x1a` = Ctrl+A–Z), `ESC` + printable (Meta), CR/LF (Enter), DEL/BS (Backspace); printable text is typed literally. An optional `paste: true` flag (default `false`, change 420) instructs the host to strip paste-end escape sequences (`ESC[201~` / `U+009B 201~`) and deliver `data` as a single tmux bracketed paste instead of converting newlines into Enter key presses. Older hosts ignore the flag and older clients omit it.
- **Agent Digest & Waiting Inbox**:
  - `terminal_frame` carries an optional `digest`: `{ messages: [{ role, text }], pending_prompt?: { title, detail?, options: [{ index, label, selected?, action }] }, activity_line?, waiting_summary? }`, an optional `alternate_screen: bool` (omitted when `false`) indicating whether the pane is on tmux's alternate screen, and optional scrollback metadata (`has_more_history: bool` omitted when `false`, `omitted_lines?: u32`, `total_lines?: u32`). Host terminal output trims trailing blank lines (including ANSI-only blank lines), extracts `digest` from up to 128 KiB of the redacted capture before tail truncation, snaps tail truncation to line boundaries within the JSON frame budget, and keeps the full encoded `terminal_frame` within `REMOTE_MAX_SNAPSHOT_BYTES`.
  - `get_terminal_history`: `{ type, request_id, session_id, before_line }` (`ReadOnly`+). Returns `terminal_history`: `{ request_id, session_id, output, has_more, omitted_lines, total_lines }` containing older normal-screen scrollback above `before_line` lines from the bottom of the trimmed capture.
  - `scroll_terminal`: `{ type, request_id, session_id, lines }` (`ChatAndApprove`+). Forwards `lines` wheel notches (positive scrolls up toward older output, negative scrolls down; clamped to `-50..=50` and sent in `TERMINAL_WHEEL_MAX_NOTCHES` chunks) when the pane is on the alternate screen; on normal screens it is a no-op.
  - `get_waiting_inbox` (`ReadOnly`+) requests, and `waiting_inbox` pushes, `{ request_id?, items: [{ session_id, project_id, project_name, session_name, agent, state, summary?, pending_prompt? }] }` across all open (non-archived) sessions that are `waiting` or `blocked`.
  - `send_approval.action` (`ChatAndApprove`+) accepts `approve`, `deny`, `enter`, `escape`, `ctrl_c`, `up`, `down`, `tab`, `back_tab`, `space`, and `digit_1`..`digit_4` so numbered CLI approval prompts, Space selection toggles, and mode toggles work without requiring `FullControl`. The host reads the screen when the action arrives (change 396): `digit_N`, `approve` and `deny` move the list's cursor to option N, to the option that says yes this once, or to the one that says no, and press Enter; `y` / `n` + Enter is sent only when no list is open. A question whose choices the host cannot count (OpenCode's `Allow once   Always allow   Reject`, the servers Claude Code finds in a folder) is a list as well (change 433), and `deny` on it, as on any list with no plain no, sends Escape, which closes it without choosing. A `(y/n)` in the command that a CLI asks about is not the question. An option that is no longer on screen, or a list with no plain yes, answers `command_result` with `ok: false` and presses nothing. So does `deny` where Escape confirms (Codex's offer of a newer model), and so do `approve`, `deny` and `digit_N` while a draft in Claude Code's input box holds the question back: the keys would go into the draft. `send_prompt` and `send_message` read the screen as well (change 440): while a list of choices is up, a text that says yes, no or a number (Japanese, English or Korean) is carried out as `approve`, `deny` or `digit_N` is, and any other text answers `command_result` with `ok: false` and types nothing.
  - A command the host cannot read answers `command_result` with `code: "UNREADABLE_COMMAND"` and is audited by its type alone.
  - **Host-side Secret Redaction**: enabled by default (`redact_secrets: true`). High-confidence API keys, JWTs, bearer tokens, PEM private keys, and sensitive `KEY=VALUE` assignments are replaced with `[REDACTED]` on the Mac host before encryption and transmission. Binary file chunks are sent as they are.
- **Remote File Browsing (`ReadOnly`+)**:
  - `list_session_files`: `{ type: "list_session_files", request_id, session_id, query? }` (`ReadOnly`+) scans the session's canonical workspace folder, filters out sensitive paths, optionally filters case-insensitively by `query`, and returns `session_files`: `{ type: "session_files", request_id, session_id, files: [{ path, file_kind, size_bytes? }], truncated? }` capped at `REMOTE_SESSION_FILES_LIMIT` (`200`) entries and `REMOTE_SESSION_FILES_MAX_BYTES` (`32_768` bytes).
  - `read_remote_file`: `{ type: "read_remote_file", request_id, session_id, path, offset?, max_bytes? }` (`ReadOnly`+) resolves `path` (`file://` prefix stripped; relative, `~/`, absolute, or unique bare filename inside the session workspace) and returns `remote_file_chunk`: `{ type: "remote_file_chunk", request_id, session_id, path, name, file_kind, mime_type, total_bytes, offset, next_offset?, is_text, text?, data_b64?, truncated? }`. Text files (`<= 512 KiB`: known text types, and other files that are valid UTF-8 without NUL bytes) are redacted via `redact_remote_secrets` when enabled and sliced on UTF-8 boundaries into `text` (`is_text: true`; `offset` and `total_bytes` count the redacted text); binary files (`<= 16 MiB`, images/audio/video/PDF/other) return Base64 chunks in `data_b64` (`is_text: false`). Both shrink chunk sizes as needed so the serialized event stays within `REMOTE_MAX_SNAPSHOT_BYTES` (`48_000` bytes) and `MAX_RELAY_FRAME_BYTES` (`65_536` bytes).
  - **Containment & Sensitive-File Rules**: Session folders blocked by `is_blocked_remote_project_path` are rejected; paths containing NUL bytes or `..` segments, symlinks resolving outside the canonical session workspace root, and macOS-protected folders outside the workspace root are denied with `FORBIDDEN_PATH`. Sensitive directories, filenames, and extensions (`.git`, `.ssh`, `.aws`, `.gnupg`, `.kube`, `.docker`, `.env`, `.env.*`, `.envrc`, `.npmrc`, `.pypirc`, `.netrc`, `id_rsa*`, `id_ed25519*`, `credentials*`, `*.pem`, `*.key`, `*.p12`, `*.pfx`) are omitted from `session_files` and rejected with `FORBIDDEN_PATH` by `read_remote_file`. Initial reads (`offset == 0`) and denials are recorded in the Mac host audit log.

### Host Permission Modes
1. **`ReadOnly`**: Allows read-only commands (`get_snapshot`, `get_session_detail`, `subscribe_terminal`, `unsubscribe_terminal`, `get_terminal_history`, `get_waiting_inbox`, `refresh_usage`, `refresh_models`, `list_session_files`, `read_remote_file`, `ping`); rejects everything else with `PERMISSION_DENIED`.
2. **`ChatAndApprove`** (the default): Adds `send_prompt`, `send_approval` (dispatched onto interactive approval menus via `tmux`), and `scroll_terminal`.
3. **`FullControl`**: Permits all commands, adding `send_raw_input`, `resize_terminal`, and workspace actions (`create_session`, `create_group`, `add_project`, `set_session_archived`, `stop_session`, `restart_session`, `rename_session`).

---

## 7. Deterministic Cross-Language Test Vectors (`v1`)

All host (`src/tests.rs::remote_350_e2ee_cross_language_test_vectors`), WebCrypto PWA (`relay/tests/crypto.test.mjs`) and Swift client (`ios/OperonRemoteKit/Tests/OperonRemoteKitTests/RemoteCryptoTests.swift`) implementations MUST match every value below byte-for-byte.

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

### Resume Vectors (change 459)
Same inputs, with `mode` `"session"` for the second transcript (`src/tests.rs::remote_459_resume_vectors_match_the_other_clients`):
- `resume_secret` (from the `"pair"` values above): `"3f558fc2b608b26ee005b84b8f147c057d5d37ccfd481e4f93d3c25becb9e098"`
- `t1` (`"session"`): `"064f313d4d082a690244a1bcea0b73ac21fd4dfdd5104f5d71c023747a37369a"`
- `resume_mix`: `"fa75002878bf27acf636e620f2d3dfd70fe0d1e2bf542f041cec7e0e3fd46b16"`
- `k_h2c`: `"b4ea3aa481988edd65e6424a277975bf68478453432e2883e0cc21e836c67025"`
- `k_c2h`: `"6674272849f93f50ee0b1f9ec6e645a57f43e7bdb18face7995f574f52ba768a"`
- `k_h2c` without a resume secret: `"094e7295fcb1bc50f8b5b32ab1891a90c7667e86a38ebdfd1d60e20ed6a5a6f2"`

### AEAD Vector (`dir = "h2c"`, `seq = 0`)
- Plaintext (16 bytes UTF-8): `"operon-vector-v1"`
- Nonce (12 bytes hex): `010000000000000000000000`
- AAD: `"operon-v1:h2c:0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef:0"`
- Output `ciphertext || tag` (hex): `"aff3424467db0c0c329a53cd95ac5804c0eac9bd7fe0093b09c987931639231c"`

---

## 8. Optional Owner Authentication Gate (`v1`)

To protect personal self-hosted deployments from public access to the PWA or relay routes. Without `SITE_AUTH_*` secrets the relay fails closed; `SITE_AUTH_ALLOW_OPEN=true` restores `mode: "open"` for local development only:

- **Lock / Misconfiguration fail-closed**: `SITE_AUTH_LOCKED=true` or missing/invalid/partial `SITE_AUTH_*` returns `503` on all UI/API routes (but `GET /api/auth/status` and `/styles.css`) and `403` on `/ws/host/*`.
- **Owner Login Gate (`SITE_AUTH_PASSWORD_HASH` + `SITE_AUTH_SESSION_SECRET`)**:
  - Password verification uses PBKDF2-SHA256 (exactly `100,000` iterations) with a random salt of at least 16 bytes and constant-time digest check.
  - Durable Object `__auth_gate__` tracks per-IP (max 5 failures / 15m, keyed solely on `CF-Connecting-IP`; `X-Forwarded-For` is ignored) and global (max 200 failures / 15m with 60s cooldown) rate limits, which return `429` + `Retry-After`.
  - Security headers include `Cross-Origin-Opener-Policy: same-origin` and `Cross-Origin-Resource-Policy: same-origin`; `/api/auth` checks cache `jti` revocation lookups for 5s and invalidate immediately on logout.
  - Browsers receive `HttpOnly; Secure; SameSite=Strict` `__Host-operon_session` HMAC-SHA256 session cookies (`Cache-Control: no-store`; over plain `http` on loopback, `operon_session` without `Secure`) that last `SITE_AUTH_SESSION_TTL_SEC` (default `86_400`, clamped to `300`..`604_800`); native mobile clients sending `X-Operon-Client: native` also receive a bearer `sessionToken` for `Authorization: Bearer <token>`.
  - While owner authentication is active, `/ws/host/:channelId` fails closed (`403`) unless `RELAY_DEPLOY_TOKEN` is configured and matched via `X-Operon-Relay-Token`.
  - While owner authentication is active, `/ws/client/:channelId` also needs a valid owner session (the browser's cookie, or `Authorization: Bearer <sessionToken>` from a native client); without one the upgrade gets `401`.

### Security Hardening (change 424)
- **Relay**: `undici` is overridden to `>=8.14.1`; `MAX_PBKDF2_ITERATIONS` matches Cloudflare Workers' `100_000` limit (higher values fail closed as `503`); login and push subscribe enforce same-origin/`Sec-Fetch-Site` checks, `application/json`, and `4_096`-byte body limits (`1_024`-char password ceiling); `POST /api/auth/logout` revokes the session `jti` inside `__auth_gate__` (capped at `512` live entries); `X-Operon-Relay-Token` comparison hashes both sides with SHA-256 before constant-time equality; `/ws/client/:channelId` blocks cross-origin browser upgrades (CSWSH); CSP narrows `connect-src` to `'self'` plus the request host WebSocket origin; `/login` redirects carry security headers and `no-store`; Web Push endpoints must match trusted push service domains over HTTPS port 443 with no credentials/IP literals, subscriptions are sanitized to whitelisted fields, and `sendPushTickle` uses `redirect: "error"` with a timeout; `relay_policy` caps `allowed_client_hashes` at `64` and disconnects lingering `pairedViaGate` sockets when both the allowlist and pairing gate are cleared.
- **iOS client**: `RelayAuthClient` and the WebSocket transport use an ephemeral `URLSession` (no disk cache, cookie storage, or credential storage) with `RelayNoRedirectDelegate` refusing HTTP redirects, validated relay origins (no paths, credentials, query/fragment, control chars, or length > 512), a `8_192`-byte pairing URI ceiling, a `1_024`-char login password ceiling, and a `65_536`-byte WebSocket message cap. Keychain items use `kSecAttrAccessibleWhenUnlockedThisDeviceOnly` with atomic update-or-add writes; the biometric lock flag lives in Keychain (migrating legacy `UserDefaults`), sheets cannot open while locked, backgrounding with the lock on locks the app and disconnects the socket, and disabling the lock requires device owner authentication.
- **Mac host**: `handle_peer_frame` rejects `hello` on an established peer, expires/caps pending handshakes (`30s` TTL, max `16`), decrypts and authenticates envelopes before rate limiting, and enforces `MAX_DECRYPTED_JSON_BYTES = 32_768`. Remote `AddProject` blocks `/` and sensitive system/credential directories (including symlink targets) while allowing macOS `/var/folders` temp paths. Host-side `redact_remote_secrets` additionally masks AWS `ASIA` STS keys, modern AI/SaaS token prefixes (`sk-or-`, `gsk_`, `pplx-`, `xai-`, `xoxe-`, `dop_v1_`, `sbp_`), and passwords inside URL userinfo.

### Security & Performance Hardening (change 453)
- **PWA & Crypto (`relay/public/crypto.js`, `relay/public/app.js`)**: `E2eeSession` assigns `seq` synchronously and serializes `_txChain`/`_rxChain` promises (preventing concurrent nonce reuse or out-of-order replay errors) while enforcing `Number.isSafeInteger` / `< Number.MAX_SAFE_INTEGER`. Handshake `ikm` buffers are zeroized after HKDF derivation. `parsePairingUri` enforces same-origin relay matching against `location.origin`, and replacing an existing pairing prompts for confirmation (`replacePairingConfirm`).
- **Relay (`relay/src/`)**: Sets `Cross-Origin-Opener-Policy: same-origin` and `Cross-Origin-Resource-Policy: same-origin`, derives `clientIpHash` strictly from `CF-Connecting-IP`, raises `AUTH_GLOBAL_MAX_FAILS` to `200` with a `60s` cooldown so distributed noise does not lock out legitimate logins, caches `jti` revocation checks for 5s (invalidated on logout), caches VAPID signing keys with private-key buffer zeroization, and dispatches Web Push wakeups in parallel via `Promise.allSettled`.
- **iOS (`ios/OperonRemoteKit/`, `ios/OperonRemoteApp/`)**: Enforces `UInt64.max` sequence overflow checks (`RemoteCryptoError.sequenceOverflow`), zeroes ephemeral secret buffers via `resetBytes(in:)`, applies `.completeFileProtection` to preview temp files, fails closed when content rule compilation yields `nil`, and purges preview temp files on appear/background/startup.
- **Mac Host (`src/remote/`)**: Uses `Zeroize` + `Drop` + redacted `Debug` for `RemoteSettings`, `HostIdentity`, `PairingOffer` (with `consume()` zeroization), `E2eeSession` (with pre-expanded `Aes256Gcm`), and `PendingHostHandshake`. `is_blocked_remote_project_path_with_home` applies ASCII case folding for APFS and blocks sensitive user dotfiles (`~/.ssh`, `~/.aws`, `~/.gnupg`, `~/.kube`, `~/.docker`, `~/.config`, `~/Library`). `open_regular_file_nofollow` opens remote files with `O_NOFOLLOW | O_CLOEXEC | O_NONBLOCK`, checks `is_file()`, and re-validates canonical paths. `ClientFinish` verifies `pairing_code` in constant time and rejects pairing a registered `client_id` under another key (narrowed by change 459); `SendPrompt` rejects plain terminals without `FullControl` and rejects control characters. `redact_remote_secrets` adds a fast path for clean text and covers multi-`KEY=VALUE` lines, JSON/YAML/TOML KV secrets, HTTP auth/cookie headers, and webhook URLs. Terminal polling uses shallow 250-line capture, `raw_capture_cache_hash` short-circuiting, a 2s waiting-inbox cache, and zero-allocation JSON length measurement.
