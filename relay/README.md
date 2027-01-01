# Operon Remote Relay & Mobile PWA

Self-hostable zero-knowledge relay and mobile Progressive Web App for [Operon](..), built for Cloudflare Workers + SQLite-backed Durable Objects using Cloudflare's `cf` CLI.

- **Outbound-only from your Mac**: Operon opens an outbound WebSocket (`wss://...:443`) to your own Worker URL — no inbound ports, no Tailscale UDP hole-punching, no firewall rewrites.
- **Zero-knowledge**: All session lists, prompts, approvals, and terminal captures are encrypted end-to-end (ECDH P-256 + ECDSA P-256 + HKDF-SHA256 + AES-256-GCM) between your Mac and paired phone. The Worker and Durable Object see only ciphertext and public SHA-256 routing hashes (`docs/REMOTE_PROTOCOL.md`).
- **Hibernatable Durable Objects**: `ChannelRelay` (`cloudflare.config.ts`) stores paired client allowlist hashes and pairing gate state in Durable Object SQLite storage and hibernates idle WebSockets so cost stays near zero on Cloudflare Free / Paid plans.
- **No Wrangler required**: Managed directly with `cf` (`cf@1.4.0`) and `cloudflare.config.ts`.

---

## The Mobile Web App

The page shows the sessions open on your Mac (archived ones are left out), with the Mac's state words, and can read their output, preview files of the session folder, answer prompts and send instructions, and, with Full control, send keys and text to the terminal. It speaks Japanese, English and Korean, chosen from the browser's language (Japanese otherwise); the sign-in and locked pages follow the request's `Accept-Language`.

What a paired device may do is the Mac's **Permission mode** (Operon → **Settings → Remote access**). The Mac checks every command:

| Permission mode | Commands it accepts |
| --- | --- |
| Read-only | `get_snapshot`, `get_session_detail`, `subscribe_terminal`, `unsubscribe_terminal`, `get_terminal_history`, `get_waiting_inbox`, `refresh_usage`, `refresh_models`, `read_remote_file`, `list_session_files`, `ping` |
| Chat & approve (default) | the above, and `send_prompt`, `send_approval`, `scroll_terminal` |
| Full control | the above, and `send_raw_input`, `resize_terminal`, `create_session`, `create_group`, `add_project`, `set_session_archived`, `stop_session`, `restart_session` |

The web app does not offer every command in the table: it sends no resize, scroll, older-history, waiting-inbox, usage, model or workspace commands.

---

## Prerequisites

- Node.js 22.18 or later (the tests import TypeScript files directly)
- A Cloudflare account (Workers Free tier works for personal single-host use)

Install dependencies:

```sh
cd relay
npm ci --ignore-scripts
```

Authenticate `cf` once:

```sh
npx cf login
```

---

## Quick Deploy (`cf`)

```sh
cd relay
npm run deploy
```

> **The relay refuses to run without owner authentication.** Until both `SITE_AUTH_PASSWORD_HASH` and `SITE_AUTH_SESSION_SECRET` are set (`npm run auth:set-password`, below), every route answers `503` and `/ws/host/*` answers `403`, so a fresh deploy is never an open relay. For local development only, `SITE_AUTH_ALLOW_OPEN=true` restores the open behaviour; never set it on a deployed Worker.

`npm run deploy` builds `.cloudflare/output/v1` via `scripts/build.mjs` (compiling TypeScript and bundling `public/` assets with `cloudflare.config.ts`) and deploys it using `npx cf deploy --prebuilt`.

The deployed URL (`https://operon-remote-relay.<your-subdomain>.workers.dev`) serves both:
- The WebSocket endpoints `/ws/host/:channelId` and `/ws/client/:channelId`
- The strict-CSP mobile PWA at `/` (installable on iOS Safari via Share → Add to Home Screen, or Android Chrome)
- Health endpoint at `GET /api/health`

To test packaging locally without deploying:

```sh
npm run build
DO_NOT_TRACK=1 npx cf deploy --dry-run --prebuilt
```

### Custom Domain & Closing `workers.dev` / Preview URLs

- **`previewUrls: false` is always set** in `cloudflare.config.ts`, so Preview and Version URLs (`<version>-operon-remote-relay.<your-subdomain>.workers.dev`) stay disabled across redeploys.
- **When using a custom domain** (for example behind Cloudflare Zone WAF or Access), pass `OPERON_RELAY_CUSTOM_DOMAIN` during deploy:

```sh
OPERON_RELAY_CUSTOM_DOMAIN=relay.example.com npm run deploy
```

  This binds the custom domain in `cloudflare.config.ts` and explicitly sets `workersDev: false`, so disabling `workers.dev` in the dashboard will not silently re-enable on the next deploy. Pass a bare hostname (no `https://` scheme or path); invalid values fail the build.
- Switching an existing relay from `workers.dev` to a custom domain requires updating the Relay URL in Operon (**Settings → Remote access**) and signing in / re-pairing on mobile.

---

## Production Security & Owner Lock (Single-User Site Auth)

### 1. Owner Login Gate (`SITE_AUTH_*`) & Fail-Closed Lock

To lock the relay site (`/` and all dashboard assets, `/api/*`, and `/ws/client/*`) so **only you** can open or pair with your Worker URL:

1. Run the interactive setup script from your local terminal (password input is masked and the password needs at least 12 characters; secrets are uploaded directly via `cf workers secrets bulk-edit --file` and never placed on CLI argv):

```sh
cd relay
npm ci
npm run auth:set-password
```

2. This generates a salted PBKDF2-SHA256 hash (`100,000` iterations, `SITE_AUTH_PASSWORD_HASH`) and a 256-bit HMAC session signing secret (`SITE_AUTH_SESSION_SECRET`), removes `SITE_AUTH_LOCKED`, and enables:
   - **Fail-closed static asset & API gating** (`runWorkerFirst: true` in `cloudflare.config.ts`) — unauthenticated requests to `/index.html`, `/app.js`, `/crypto.js`, `/sw.js`, `/manifest.webmanifest`, `/api/health`, `/api/push/*`, and `/ws/client/*` receive `401`. Only what the sign-in page and the home-screen icon need is public: `/styles.css`, `/login.js`, `/i18n.js`, `/icon-192.png`, `/icon-512.png`, and `/apple-touch-icon.png`.
   - **`HttpOnly; Secure; SameSite=Strict` `__Host-operon_session` cookies** for browsers, and optional `Authorization: Bearer <sessionToken>` for native mobile apps logging in with `X-Operon-Client: native`.
   - **Durable Object brute-force lockout** (`__auth_gate__`): 5 failed logins per IP (or 20 globally) within 15 minutes triggers a `429` lockout for 15 minutes.
   - **Strict `RELAY_DEPLOY_TOKEN` requirement**: while owner authentication is active, `/ws/host/*` fails closed (`403`) unless `RELAY_DEPLOY_TOKEN` is configured and matched via `X-Operon-Relay-Token`.

> If `SITE_AUTH_LOCKED=true` is set, or the `SITE_AUTH_*` secrets are missing, partial or malformed (and `SITE_AUTH_ALLOW_OPEN=true` is not set for local development), the Worker fails closed with HTTP `503`.

### 2. Protect `/ws/host/*` with a Deploy Token (`RELAY_DEPLOY_TOKEN`)

When owner authentication is enabled, `RELAY_DEPLOY_TOKEN` is mandatory so only your Mac can register host channels on your Worker URL. Set it before the owner password if your Mac already uses this relay: once owner authentication is on, the Mac gets `403` until both sides hold the same token.

```sh
openssl rand -hex 32 | pbcopy   # a new token, on the clipboard only
npx cf workers secrets update RELAY_DEPLOY_TOKEN --worker operon-remote-relay --type secret_text
```

`cf` asks for the value; paste it there (never put secret values on command-line arguments). Then paste the same token into Operon → **Settings → Remote access**, under **Deploy token (optional)**, and press **Save settings**; the Mac sends it as `X-Operon-Relay-Token`.

### 3. Zero-Payload Web Push Wakeup (VAPID)

When configured, the host sends a `push_wakeup` frame with the waiting count whenever the number of sessions that need you rises; the Worker sends an **empty payloadless Web Push tickle** so mobile browsers wake up the PWA without ever sending task content through Apple/Google/Mozilla push services.

Generate an ECDSA P-256 VAPID keypair locally with OpenSSL or Node, then upload secrets (`cf` asks for each value):

```sh
npx cf workers secrets update VAPID_PUBLIC_KEY --worker operon-remote-relay --type secret_text
npx cf workers secrets update VAPID_PRIVATE_KEY --worker operon-remote-relay --type secret_text
npx cf workers secrets update VAPID_SUBJECT --worker operon-remote-relay --type secret_text
```

- `VAPID_PUBLIC_KEY`: uncompressed 65-byte P-256 point encoded as Base64url (no padding).
- `VAPID_PRIVATE_KEY`: 32-byte raw P-256 scalar (Base64url), PKCS#8 Base64url, or EC JWK JSON.
- `VAPID_SUBJECT`: `mailto:you@example.com` or `https://your-worker.example.com`.

---

## Development & Verification

```sh
cd relay
npm run deps:check  # Verify node_modules matches package-lock.json
npm run deps:sync   # Sync node_modules via npm ci --ignore-scripts when stale
npm run cf -- --version  # Run the locked cf CLI after verifying node_modules
npm run dev         # Local dev server (cf dev → Vite + workerd) at http://localhost:5173
npm run typecheck   # TypeScript strict check
npm test            # Node built-in test runner: E2EE test vectors + ChannelRelay DO integration tests
npm run build       # TypeScript emit + .cloudflare/output/v1 asset & manifest bundle
```

Every `npm run` script verifies `node_modules` against `package-lock.json` via `scripts/check-deps.mjs` and refuses to run against stale dependencies. From the repository root, `make relay.sync` installs or resyncs `relay/node_modules`.
