# Plan: advised dependencies are updated

- **Spec**: n/a (`bugfix` route — the finding is below)
- **Approved**: pending — `dependencies` is a paused surface (docs/sdlc/risk.yaml); a person approves
- **Status**: draft

## The finding

The weekly scan (`.github/workflows/scheduled-scan.yml`, run 47818150008 on
2026-12-07) failed its dependency audit on three advisories for crates the
macOS app builds, and `make wt.new` has been printing the failure to every
change started since (`scripts/scan-notice.sh`):

| Advisory | Crate | Locked | Patched | Reached through |
|---|---|---|---|---|
| RUSTSEC-2026-0650 — parsing `Value` from untrusted input can overflow the stack | serde_json | 1.0.154 | >= 1.0.157 | Operon itself, syntect |
| RUSTSEC-2026-0649 — deserializing `RawValue` from a `Map` skips validation | serde_json | 1.0.154 | >= 1.0.157 | Operon itself, syntect |
| RUSTSEC-2026-0592 — stack overflow in `Url::origin()` on nested `blob:` URLs | url | 2.5.8 | >= 2.5.9 | webbrowser ← egui-winit ← eframe |

## How exposed Operon was

Measured, not assumed. Both serde_json advisories go through the
`$serde_json::private::RawValue` token, which the deserializer honours only
with the `raw_value` feature; `cargo tree -e features -i serde_json` shows
`default` and `std` only. The advisory's own reproduction
(`payload(400)` into `serde_json::Value`) run against `serde_json = "=1.0.154"`
with default features returns normally — no overflow. Operon does not call
`Url::origin`; webbrowser parses the URL a person clicked. So none of the three
was reachable in this build: the update is what turns the scan green again, and
it keeps the lock off releases the advisory database names, so a later feature
change (turning `raw_value` on) cannot quietly make one reachable.

## The fix

`cargo update -p serde_json -p url` — semver-compatible, lock only:
serde_json 1.0.154 → 1.0.157, url 2.5.8 → 2.5.9, and form_urlencoded
1.2.2 → 1.2.3, which url 2.5.9 requires. `Cargo.toml` does not change.

## Files that change

| File | Change |
|---|---|
| `Cargo.lock` | the three versions above |
| `src/tests.rs` | `the_lock_holds_no_release_an_advisory_names`: the lock's serde_json and url are at or past the patched releases |
| `docs/sdlc/changes/335-advised-dependencies-are-updated/` | state, plan, verification |

## Risks

| Risk | How it shows up | What catches it |
|---|---|---|
| A patch release changes parsing behaviour Operon relies on (transcripts, hook payloads, store) | a JSON-reading test fails | the full suite on CI; every store, history and hook test parses through serde_json |
| The guard re-states the fix and goes stale when the next advisory lands | it only names these two crates | it is a floor, not the scan; the weekly scan stays the detector |

## What this change does not do

The scan's result reaches nobody but the next `make wt.new`; CI's merge gate
runs no audit. Whether an advisory should block a merge (and so block unrelated
work on the day one is published) is a policy for the person, not this change.
