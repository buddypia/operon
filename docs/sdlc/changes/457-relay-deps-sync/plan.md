# Plan: Prevent stale relay/node_modules drift

## Goal
1. Every `relay/` npm script, `build.mjs`, and `auth-setup.mjs` fails closed when `relay/node_modules` drifts behind `relay/package-lock.json` (for example after pulling a `cf` upgrade such as change 431).
2. `make wt.new` automatically resyncs an already-installed stale `relay/node_modules` on the main checkout in best-effort mode (and stays a silent no-op when absent or already synced), and `make relay.sync` installs or resyncs on demand.
3. Setup documentation recommends `npm ci --ignore-scripts` and notes `npm run deps:check`, `npm run deps:sync`, and `npm run cf -- --version`.

## Files that change

| File | Role |
|---|---|
| `relay/scripts/check-deps.mjs` | Zero-dependency lockfile-vs-`node_modules` verifier and `npm ci --ignore-scripts` sync helper |
| `relay/package.json` | Add `deps:check`, `deps:sync`, `cf`, and `pre*` hooks invoking `scripts/check-deps.mjs` while keeping `"dev": "cf dev"` |
| `relay/scripts/build.mjs` | Call `assertRelayDepsInSync(root)` before loading config, cleaning output, or compiling |
| `relay/scripts/auth-setup.mjs` | Call `assertRelayDepsInSync(relayRoot)` before uploading secrets via `node_modules/.bin/cf` |
| `scripts/sync-relay-deps.sh` | Main-checkout drift sync helper with `--install`, `--best-effort`, `--dir`, non-blocking lock, and stderr-only output |
| `Makefile` | Run `scripts/sync-relay-deps.sh --best-effort` from `wt.new` (skipped under `DRY=1`) and add `relay.sync` |
| `relay/README.md`, `README.md`, `README.ja.md`, `README.ko.md` | Switch setup commands from `npm install` to `npm ci --ignore-scripts` and document sync/check commands |
| `relay/tests/deps.test.mjs` | Node tests covering synced, missing, stale, integrity mismatch, unexpected package, missing bin, lockfile drift, optional packages, and `build.mjs` refusal |
| `src/tests.rs` | Add `relay_457_guards_against_stale_node_modules` checking wiring, Makefile integration, and `sync-relay-deps.sh` behavior |

## Decisions
- Avoided modifying high-risk `gate-configuration` files (`.claude/*`, `.githooks/*`, `.github/workflows/*`, `docs/sdlc/risk.yaml`) by enforcing drift checks inside `relay/` itself and wiring best-effort sync into `Makefile` `wt.new`.
- Used `npm ci --ignore-scripts --no-audit --no-fund` everywhere to keep installs deterministic and aligned with CI.
- Left `relay/node_modules` untouched when absent during `make wt.new` so Rust-only contributors pay zero install cost.
- Kept all `scripts/sync-relay-deps.sh` output on `stderr` so `make wt.new`'s JSON `stdout` stays clean.
