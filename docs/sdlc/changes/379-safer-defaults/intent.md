# Intent: the defaults that decide what runs unasked are the safe ones

- **Status**: proposed
- **Opened**: 2026-12-20

The person asked for a security review's findings on this repository to be
turned into work. These are the ones about defaults: what Operon does on a
fresh install, before anyone has chosen anything.

## Problem

- A fresh install answers a CLI's "do you trust this folder" question by
  itself (`default_auto_approve_workspace_prompts` was `true`). Trusting a
  folder lets a cloned repository's own settings run: its hooks, environment
  and MCP servers. A folder a paired phone registered with `AddProject` was
  trusted the same way, though nobody at the Mac chose it.
- Every managed hook script (and both statusLine readers) runs in every pane on
  the machine, hands the event to the script beside `$OPERON_HOOK_ENDPOINT`,
  and sources that file. A repository's CLI settings can set that variable for
  its hooks, so it could point both at files it ships.
- A newly paired phone started in `ChatAndApprove`: a lost or stolen phone
  could type into agents and approve prompts.
- The relay served everything to anyone when deployed without the two
  `SITE_AUTH_*` secrets.
- Secret masking knew few token shapes, and the cross-CLI handoff bundle, which
  another vendor's CLI reads, was not masked at all.

## Desired outcome

A fresh install runs nothing a repository or a phone asked for until the person
chooses it at the Mac. Choices already saved stay as they were.

## Constraints this change inherits

- The store is high risk and paused (`docs/sdlc/risk.yaml`): one new field,
  `#[serde(default)]`, no schema version change, and the existing
  `auto_approve_workspace_prompts` value is kept when present.
- Change 362's hand-off between the stable and development installs keeps
  working: a sibling data directory's hook directory is still followed.

## Not in scope

- A time limit on `FullControl`, and Mac-side confirmation of a phone's first
  raw input.
- `$OPERON_EXECUTABLE`, which the SessionStart hook also runs from the
  environment; it is the same shape and wants its own change.
- Masking the `source.jsonl` snapshot a handoff keeps; only the bundle is sent.
