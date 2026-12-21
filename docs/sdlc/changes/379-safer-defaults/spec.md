# Spec: the defaults that decide what runs unasked are the safe ones

- **Intent**: `./intent.md`
- **Status**: proposed

## Requirements

1. A fresh store has `auto_approve_workspace_prompts` off, and a store without
   the field reads it as off. A store that says `true` keeps `true`.
2. A project a paired phone registered with `AddProject` is recorded in
   `Store::remote_added_projects` in the same write that adds it, and a session
   launched in it never has the folder-trust question answered automatically,
   whatever the switch says. A folder that was already a project, or one added
   at the Mac, is not marked. The mark survives saving and relaunching.
3. Every generated hook and statusLine script ignores `$OPERON_HOOK_ENDPOINT`
   (unsets it before anything reads it) unless it names
   `<data directory>/agent-hooks/endpoint.env`, where the data directory is the
   script's own or a sibling of it, the hook directory is owned by the person,
   is `0700` and is not a symbolic link, and an existing endpoint file is the
   person's and not a symbolic link.
4. `RemotePermissionMode::default()` is `ReadOnly`, so new remote settings and
   settings that name no mode start read-only. Settings that name a mode keep it.
5. Secret masking covers Stripe test, restricted and webhook keys, Google OAuth
   tokens and client secrets, AWS temporary keys, Slack app tokens, Shopify,
   Supabase, PyPI and others, and the password in `scheme://user:password@host`,
   both in what leaves the Mac (`redact_remote_secrets`) and in a port's command
   line (`SECRET_VALUE_PREFIXES`, JWT and PEM included). The handoff bundle
   masks its turns, task and note before anything is chosen or cut, and stays
   within `HANDOFF_BUNDLE_MAX_BYTES`.

## Also in this change (outside the Rust suite)

The relay (`relay/src/auth.ts`) treats missing `SITE_AUTH_*` secrets as
misconfigured: 503 on every route and 403 on `/ws/host/*`, unless
`SITE_AUTH_ALLOW_OPEN=true` is set for local development. Checked by
`relay/tests/auth.test.mjs` test 0 (`node --test tests/*.test.mjs`).

## Acceptance

Every requirement has a test that fails without it, and the mutation sweep in
`mutations.py` shows each guard going red when its part is undone.
