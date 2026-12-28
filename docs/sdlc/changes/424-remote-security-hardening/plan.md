# Plan: Harden relay, iOS app, and Mac remote bridge security

## Goal
1. Eliminate known dependency CVEs (`undici` `8.13.1` -> `>=8.14.1`) in `relay/` and harden Cloudflare Workers relay endpoints against SSRF, session retention after logout, PBKDF2 DoS/runtime crash, timing oracles, CSWSH, overly broad CSP, and lingering `pairedViaGate` sockets.
2. Harden the iPhone app (`ios/`) against HTTP redirect Bearer-token leaks, disk caching/cookie leakage, unvalidated relay origins, oversized pairing URIs/WebSocket frames, weak Keychain accessibility/non-atomic writes, insecure `UserDefaults` biometric lock storage, and unguarded lock-screen/password-input edge cases.
3. Harden the Mac remote bridge (`src/remote/`) against `hello` overwrite of established peers, pending handshake exhaustion/timeout gaps, rate-limit-before-auth responses, oversized decrypted JSON payloads, sensitive directory registration via remote `AddProject`, and missing secret redaction patterns (AWS `ASIA`, modern AI keys, URL credentials).

## Files that change

| File | Role |
|---|---|
| `relay/package.json`, `relay/package-lock.json` | Override `undici` to `>=8.14.1` to address 2026 High CVEs |
| `relay/src/webpush.ts` | Enforce trusted Web Push host allowlist, block credentials/non-443 ports/IP literals, normalize subscription payload, pass `redirect: "error"` and timeout |
| `relay/src/auth.ts` | Align `MAX_PBKDF2_ITERATIONS` to `100_000`, validate and return `jti` on token verify, add login length/size constants, check `Sec-Fetch-Site` |
| `relay/src/channel_do.ts` | Add `revoked_session_jtis` store, sanitize push subscriptions, cap allowed clients, close `pairedViaGate` sockets when allowlist and gate are cleared |
| `relay/src/index.ts` | Revoke session `jti` on logout, enforce login/push body size limits and same-origin/CSWSH checks, SHA-256 hash deploy token comparison, narrow CSP `connect-src`, add security headers on `/login` redirect |
| `relay/tests/auth.test.mjs`, `relay/tests/channel_do.test.mjs` | Security regression tests for relay auth, SSRF, CSWSH, CSP, logout revocation, and Kill Switch behavior |
| `ios/OperonRemoteKit/Sources/OperonRemoteKit/AuthClient.swift` | Ephemeral `URLSession` with no cookies/cache, `RelayNoRedirectDelegate`, origin validation, password length limit, redirect rejection |
| `ios/OperonRemoteKit/Sources/OperonRemoteKit/RemoteCrypto.swift` | Enforce origin path/length/control-char checks, pairing URI size limit, explicit `SystemRandomNumberGenerator` fallback |
| `ios/OperonRemoteApp/KeychainStore.swift` | Use `kSecAttrAccessibleWhenUnlockedThisDeviceOnly`, atomic `SecItemUpdate`-then-`SecItemAdd`, store biometric lock flag in Keychain with legacy migration |
| `ios/OperonRemoteApp/RemoteConnectionManager.swift` | Hardened ephemeral no-redirect WebSocket session, `maximumMessageSize = 65_536`, Keychain-backed biometric lock state, `pauseForLock()` |
| `ios/OperonRemoteApp/Views/RootView.swift`, `SettingsView.swift`, `OwnerLoginView.swift` | Gate sheets while locked, disconnect while locked in background, require auth before disabling lock, cap/clear password field |
| `ios/OperonRemoteKit/Tests/OperonRemoteKitTests/SecurityHardeningTests.swift` | Swift unit tests for origin/URI limits, auth guards, and redirect blocking |
| `src/remote/bridge.rs` | Reject `hello` on established peer, TTL/cap pending peers, decrypt before rate limit, enforce `MAX_DECRYPTED_JSON_BYTES = 32_768` |
| `src/remote/ui.rs` | Block sensitive system and credential directories (with symlink canonicalization) on remote `AddProject` |
| `src/remote/agent_view.rs` | Redact AWS `ASIA` keys, additional AI/SaaS token prefixes, and URL passwords |
| `src/i18n_tables.rs` | Sorted EN/KO translations for the blocked remote project path error |
| `src/tests.rs` | Regression tests for bridge, `AddProject` path blocking, and secret redaction |
| `docs/REMOTE_PROTOCOL.md`, `docs/features/settings/spec.md` | Document change 424 security invariants and test names |

## Decisions
- Keep `Cargo.toml` and `Cargo.lock` untouched (`high paused` `dependencies` risk surface); no macOS Rust crate CVE requires modifying them.
- Use `overrides` for `undici` in `relay/package.json` instead of forcing breaking upgrades to `cf` or `vite`.
- Enforce a trusted standard Web Push host allowlist (`push.apple.com`, `push.services.mozilla.com`, `fcm.googleapis.com`, `android.googleapis.com`, `notify.windows.com`, `push.opera.com`, `push.samsungosp.com`) plus `redirect: "error"` so VAPID headers cannot be exfiltrated via SSRF or redirects.
- Store revoked session `jti` values in the existing `__auth_gate__` Durable Object with expiration pruning and a cap of 512 entries so logout immediately invalidates both cookies and native Bearer tokens without adding new infrastructure.
- Move the biometric lock flag from `UserDefaults` to Keychain with `kSecAttrAccessibleWhenUnlockedThisDeviceOnly` (verified `Info.plist` has no background modes).
- Enforce decryption before rate limiting on established peers so unauthenticated/tampered envelopes always disconnect immediately without returning an encrypted `RATE_LIMITED` frame.
