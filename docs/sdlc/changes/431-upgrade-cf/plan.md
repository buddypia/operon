# Plan: Upgrade pinned cf CLI in relay to exact 1.4.0

## Goal
1. Developers and CI run the latest pinned Cloudflare `cf` CLI (`1.4.0`) in `relay/` without floating range drift (`^1.0.0-beta.21`) or update warnings, while keeping all documented and scripted `cf` commands passing verification.

## Files that change

| File | Role |
|---|---|
| `relay/package.json` | Pin `devDependencies.cf` to exact `"1.4.0"` (preserving `overrides.undici` `>=8.14.1`) |
| `relay/package-lock.json` | Lock `node_modules/cf` to `1.4.0` and updated transitive metadata (`undici` stays `8.14.1`) |
| `relay/README.md` | Update the stated pinned version from ``cf@^1.0.0-beta.21`` to ``cf@1.4.0`` |
| `relay/tests/docs.test.mjs` | Pass a placeholder JSON payload file when dry-running `cf workers secrets bulk-edit --file` because `cf@1.4.0` validates `--file` paths even under `--dry-run` |
| `src/tests.rs` | Add `relay_431_cf_version_is_pinned_and_locked` asserting exact version alignment across `package.json`, `package-lock.json`, and `relay/README.md` |

## Decisions
- Exact version pin `"cf": "1.4.0"` chosen over range `"^1.4.0"` to follow `cf-cli` lockfile pinning guidance and prevent silent version drift across CI and developer machines.
- Updated `relay/tests/docs.test.mjs` instead of rewriting `relay/README.md` prose so `cf@1.4.0` still validates `workers secrets bulk-edit --file <path>` directly against the real CLI.
- No live Relay deployment is performed in this change because runtime Worker code and static assets are unchanged.
