# Operon Remote Relay & Mobile PWA

Self-hostable zero-knowledge relay and mobile Progressive Web App for [Operon](..), built for Cloudflare Workers + SQLite-backed Durable Objects using Cloudflare's `cf` CLI.

- **Outbound-only from your Mac**: Operon opens an outbound WebSocket (`wss://...:443`) to your own Worker URL — no inbound ports, no Tailscale UDP hole-punching, no firewall rewrites.
- **Zero-knowledge**: All session lists, prompts, approvals, and terminal captures are encrypted end-to-end (ECDH P-256 + ECDSA P-256 + HKDF-SHA256 + AES-256-GCM) between your Mac and paired phone. The Worker and Durable Object see only ciphertext and public SHA-256 routing hashes (`docs/REMOTE_PROTOCOL.md`).
- **Hibernatable Durable Objects**: `ChannelRelay` (`cloudflare.config.ts`) stores paired client allowlist hashes and pairing gate state in Durable Object SQLite storage and hibernates idle WebSockets so cost stays near zero on Cloudflare Free / Paid plans.
- **No Wrangler required**: Managed directly with `cf` (`cf@^1.0.0-beta.21`) and `cloudflare.config.ts`.

---

## Prerequisites

- Node.js 22+
- A Cloudflare account (Workers Free tier works for personal single-host use)

Install dependencies:

```sh
cd relay
npm install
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

---

## Optional Production Hardening

### 1. Protect `/ws/host/*` with a Deploy Token (`RELAY_DEPLOY_TOKEN`)

If you want only your Mac to register host channels on your Worker URL, set `RELAY_DEPLOY_TOKEN` on the Worker and paste the exact same secret into Operon → 設定 → リモート接続 → Relay deploy token (`X-Operon-Relay-Token`):

```sh
npx cf workers secrets update operon-remote-relay \
  --secret RELAY_DEPLOY_TOKEN
```

### 2. Zero-Payload Web Push Wakeup (VAPID)

When configured, the host sends `control.push_notify` metadata when a session awaits approval, errors, or finishes; the Worker sends an **empty payloadless Web Push tickle** so mobile browsers wake up the PWA without ever sending task content through Apple/Google/Mozilla push services.

Generate an ECDSA P-256 VAPID keypair locally with OpenSSL or Node, then upload secrets:

```sh
npx cf workers secrets update operon-remote-relay --secret VAPID_PUBLIC_KEY
npx cf workers secrets update operon-remote-relay --secret VAPID_PRIVATE_KEY
npx cf workers secrets update operon-remote-relay --secret VAPID_SUBJECT
```

- `VAPID_PUBLIC_KEY`: uncompressed 65-byte P-256 point encoded as Base64url (no padding).
- `VAPID_PRIVATE_KEY`: 32-byte raw P-256 scalar (Base64url), PKCS#8 Base64url, or EC JWK JSON.
- `VAPID_SUBJECT`: `mailto:you@example.com` or `https://your-worker.example.com`.

---

## Development & Verification

```sh
cd relay
npm run typecheck   # TypeScript strict check
npm test            # Node built-in test runner: E2EE test vectors + ChannelRelay DO integration tests
npm run build       # TypeScript emit + .cloudflare/output/v1 asset & manifest bundle
```
