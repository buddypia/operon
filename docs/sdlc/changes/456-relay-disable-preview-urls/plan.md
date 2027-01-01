# Plan: relay disable preview urls

## Goal
1. `operon-remote-relay` always deploys with `previewUrls: false` so Preview and Version URLs stay closed across redeploys.
2. Self-hosters who deploy behind a custom domain can pass `OPERON_RELAY_CUSTOM_DOMAIN=<hostname>` so `cloudflare.config.ts` binds the custom domain and explicitly sets `workersDev: false` (preventing dashboard-disabled `workers.dev` from re-opening on redeploy), while deployments without a custom domain continue serving on `workers.dev`.

## Files that change

| File | Role |
|---|---|
| `relay/cloudflare.config.ts` | Always set `previewUrls: false`; validate optional `OPERON_RELAY_CUSTOM_DOMAIN` and set `domains` + `workersDev: false` when provided, else `workersDev: true` |
| `relay/README.md` | Document permanent `previewUrls: false` and opt-in `OPERON_RELAY_CUSTOM_DOMAIN` workflow using example hostnames only |
| `relay/tests/config.test.mjs` | Verify default config, custom-domain config, invalid hostname rejection, built output config, and `cf deploy --dry-run --prebuilt` |
| `src/tests.rs` | Add `relay_456_disables_preview_urls_and_closes_workers_dev_for_custom_domains` asserting config, docs, and test file presence |

## Decisions
- Kept `workersDev: true` as the default when `OPERON_RELAY_CUSTOM_DOMAIN` is unset because this public repository is self-hostable for users without a custom domain and the live relay keeps existing pairing on `workers.dev`.
- Always set `previewUrls: false` in `relay/cloudflare.config.ts` so Preview / Version URLs cannot re-open on future deploys.
- Used `globalThis.process?.env` in `relay/cloudflare.config.ts` so `tsc --noEmit` stays strict without adding `@types/node` to `relay/tsconfig.json`.
- Validated `OPERON_RELAY_CUSTOM_DOMAIN` as a strict bare RFC 1123 multi-label hostname (max 253 chars) and failed closed on schemes, paths, ports, or whitespace.
