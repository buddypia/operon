# Plan: Mix a pairing-derived secret into reconnect keys

## Goal
1. Once a phone has paired with this version on both sides, the keys of every later session also depend on a secret from that pairing, so recorded traffic stays closed to someone who later breaks the P-256 key exchange.
2. A phone that is already paired keeps connecting, and gets the secret by scanning a new QR code. So does a revoked one.
3. A relay cannot make either side fall back to the older keys, and another key cannot pair under a registered `client_id`.

## Files that change

| File | Role |
|---|---|
| `src/remote/crypto.rs` | `derive_resume_secret`, `compute_resume_mix`, the `resume` fields of the three flights, and the host's checks on them |
| `src/remote/config.rs` | `ResumeSecret` (redacted, zeroized) and `PairedDevice.resume_secret` |
| `src/remote/bridge.rs` | Store the secret, and let a registered device pair again under its own key |
| `relay/public/crypto.js` | The same derivation with a non-extractable HMAC key |
| `relay/public/app.js` | Keep the key with the paired host and use it in a session |
| `ios/OperonRemoteKit/Sources/OperonRemoteKit/RemoteCrypto.swift` | The same derivation and fields |
| `ios/OperonRemoteApp/KeychainStore.swift` | `PairedHostRecord.resumeSecretB64` |
| `ios/OperonRemoteApp/RemoteConnectionManager.swift` | Keep the secret after pairing and use it in a session |
| `docs/REMOTE_PROTOCOL.md` | The derivation, the negotiation, its limits and the vectors |
| `docs/features/settings/spec.md` | Behaviour 35 |
| `CHANGELOG.md` | What a person has to do for it to take effect |
| `src/tests.rs` | `remote_459_*` |
| `relay/tests/crypto.test.mjs` | The vectors and both halves of the handshake |
| `ios/OperonRemoteKit/Tests/OperonRemoteKitTests/RemoteCryptoTests.swift` | The vectors and both halves of the handshake |

## Decisions
- A pre-shared secret, over adding ML-KEM: no new dependency, and the same few lines on all three sides instead of ML-KEM support in each of them. Signatures stay P-256, and the documents say so.
- The session mixes in an HMAC of the secret, not the secret: the browser then holds it as a key it cannot export.
- Optional fields and `v` still `1`, over a new protocol version: a side that does not know them ignores them, so Mac, relay and phone can be updated in any order.
- The stored record decides in a session, and the encrypted finish repeats the answer when pairing, over signing the flags: signing them would change `t1` and every existing vector.
- Pairing again is allowed under the registered key only. Change 453 refused every registered `client_id`, which left no way to move a paired phone over, and no way back after a revocation.
