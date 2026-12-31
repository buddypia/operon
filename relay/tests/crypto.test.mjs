import test from "node:test";
import assert from "node:assert/strict";
import { webcrypto } from "node:crypto";
import {
  E2eeSession,
  clientAllowHash,
  computeClientFinishMessage,
  computePairProof,
  computeTranscriptT1,
  deriveSessionKeys,
  fromBase64Url,
  generateClientIdentityKeypair,
  hexDecode,
  hexEncode,
  pairingGateHash,
  parsePairingUri,
  startClientHandshake,
  toBase64Url,
} from "../public/crypto.js";

if (!globalThis.crypto) {
  globalThis.crypto = webcrypto;
}

const TE = new TextEncoder();

async function importRawEcPrivateKey(privBytes32, pubBytes65, usages, algorithmName) {
  const jwk = {
    kty: "EC",
    crv: "P-256",
    x: toBase64Url(pubBytes65.slice(1, 33)),
    y: toBase64Url(pubBytes65.slice(33, 65)),
    d: toBase64Url(privBytes32),
    ext: true,
    key_ops: usages,
  };
  return crypto.subtle.importKey(
    "jwk",
    jwk,
    { name: algorithmName, namedCurve: "P-256" },
    true,
    usages,
  );
}

test("cross-language deterministic E2EE vectors match Rust verbatim", async () => {
  const channelId = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
  const clientId = "00112233-4455-6677-8899-aabbccddeeff";

  const hostPub = hexDecode(
    "040217e617f0b6443928278f96999e69a23a4f2c152bdf6d6cdf66e5b80282d4ed194a7debcb97712d2dda3ca85aa8765a56f45fc758599652f2897c65306e5794",
  );
  const clientPub = hexDecode(
    "04d65a93977caa3d1b081852ff57a79e465f1660577304baead505dd3a48589cf350185e895372df6221ea3a137557e473fddb6755f05bd507c3c533fce9c91285",
  );
  const hostEphPub = hexDecode(
    "0451a7580833898ea1b183cbd7350a4099078c6ef1c1e18e970cd7683035f25e7d0110522712b0b5a7cff081685486984a94e6831edac46e7360fa9d834a7a81a1",
  );
  const clientEphPub = hexDecode(
    "045b36890dacbd7c9a96bb74a1ee28b3d2d75b72e09a20ef25cf8e6fd8a9f0350d0e14bed8d4682a34d83538bdff5b96e89a6666ec0db5745d02fa1210072df75a",
  );
  const hostNonce = new Uint8Array(32).fill(0x55);
  const clientNonce = new Uint8Array(32).fill(0x66);
  const pairingCode = new Uint8Array(32).fill(0x77);
  const clientEphPriv = new Uint8Array(32).fill(0x44);

  assert.equal(
    await pairingGateHash(pairingCode),
    "455be2f17e994f8bc4db05eea47c11171c008b96add71e99816f66a7f2db1de6",
  );
  assert.equal(
    await clientAllowHash(clientPub),
    "0e3a51fa29447398bc5a4fdc8c606e24827209747aefbb0d59bcfc836f5e6eb2",
  );

  const t1 = await computeTranscriptT1({
    channelId,
    hostPub65: hostPub,
    clientId,
    clientPub65: clientPub,
    clientEphPub65: clientEphPub,
    clientNonce32: clientNonce,
    hostEphPub65: hostEphPub,
    hostNonce32: hostNonce,
    mode: "pair",
  });
  assert.equal(
    hexEncode(t1),
    "2462eafcbfe7930e4db9a17d4a4d9b2f4482892c93505850ab47a6d22ff0b52d",
  );
  assert.equal(
    hexEncode(await computeClientFinishMessage(t1)),
    "f159c99a9a56a3b448809d949761a6cbd2468cbbfd3104f7c28034c95f01af85",
  );
  assert.equal(
    hexEncode(await computePairProof(pairingCode, t1)),
    "8e96e864bb79cd23e9ea98201f1945fbfe86525c83371ffc3be8283959c6fa42",
  );

  const clientEphKey = await importRawEcPrivateKey(clientEphPriv, clientEphPub, ["deriveBits"], "ECDH");
  const hostEphPublicKey = await crypto.subtle.importKey(
    "raw",
    hostEphPub,
    { name: "ECDH", namedCurve: "P-256" },
    false,
    [],
  );
  const shared = new Uint8Array(
    await crypto.subtle.deriveBits({ name: "ECDH", public: hostEphPublicKey }, clientEphKey, 256),
  );
  assert.equal(
    hexEncode(shared),
    "5238f9f956812e75918895390fa057a2063aa66d4d5eefbe6ecdcf78342d2922",
  );

  const { kH2c, kC2h } = await deriveSessionKeys(t1, shared, pairingCode);
  assert.equal(
    hexEncode(kH2c),
    "63b3102d2ec02398b06b9c6333d8a3a6db49215866eebca0fce860ee2e887851",
  );
  assert.equal(
    hexEncode(kC2h),
    "f4c1f8ebc1edffd6b747c5ddd5cd10fe9984e4dd21f07de4145a11cd1a6224df",
  );

  const hostEnc = await E2eeSession.createHost({ channelId, kH2c, kC2h, nextRxSeq: 0 });
  const clientDec = await E2eeSession.createClient({ channelId, kH2c, kC2h, txSeq: 0 });
  const env = await hostEnc.encryptBytes(TE.encode("operon-vector-v1"));
  assert.equal(
    hexEncode(fromBase64Url(env.ct)),
    "aff3424467db0c0c329a53cd95ac5804c0eac9bd7fe0093b09c987931639231c",
  );
  assert.equal(new TextDecoder().decode(await clientDec.decryptBytes(env)), "operon-vector-v1");
});

test("3-flight handshake with Web Crypto rejects replay, tampering, and swapped direction", async () => {
  const channelId = "ab".repeat(32);
  const pairingCode = new Uint8Array(32).fill(0x2a);
  const hostIdent = await generateClientIdentityKeypair(true);
  const clientIdent = await generateClientIdentityKeypair(false);
  const clientId = crypto.randomUUID();

  const hs = await startClientHandshake({
    channelId,
    hostPub65: hostIdent.publicKeyBytes,
    clientId,
    clientPrivateKey: clientIdent.privateKey,
    clientPub65: clientIdent.publicKeyBytes,
    mode: "pair",
    pairingCode32: pairingCode,
    deviceName: "Unit Test Phone",
  });

  // Simulate host half using Web Crypto
  const hostEph = await crypto.subtle.generateKey({ name: "ECDH", namedCurve: "P-256" }, false, ["deriveBits"]);
  const hostEphPub65 = new Uint8Array(await crypto.subtle.exportKey("raw", hostEph.publicKey));
  const hostNonce32 = crypto.getRandomValues(new Uint8Array(32));
  const t1 = await computeTranscriptT1({
    channelId,
    hostPub65: hostIdent.publicKeyBytes,
    clientId: hs.hello.client_id,
    clientPub65: fromBase64Url(hs.hello.client_pub),
    clientEphPub65: fromBase64Url(hs.hello.client_eph_pub),
    clientNonce32: fromBase64Url(hs.hello.client_nonce),
    hostEphPub65,
    hostNonce32,
    mode: "pair",
  });
  const hostSig = new Uint8Array(
    await crypto.subtle.sign({ name: "ECDSA", hash: "SHA-256" }, hostIdent.privateKey, t1),
  );
  const clientEphKey = await crypto.subtle.importKey(
    "raw",
    fromBase64Url(hs.hello.client_eph_pub),
    { name: "ECDH", namedCurve: "P-256" },
    false,
    [],
  );
  const shared = new Uint8Array(
    await crypto.subtle.deriveBits({ name: "ECDH", public: clientEphKey }, hostEph.privateKey, 256),
  );
  const { kH2c, kC2h } = await deriveSessionKeys(t1, shared, pairingCode);
  const hostSession = await E2eeSession.createHost({ channelId, kH2c, kC2h, nextRxSeq: 0 });

  const { finishEnv, session: clientSession } = await hs.finish({
    type: "server_hello",
    host_eph_pub: toBase64Url(hostEphPub65),
    host_nonce: toBase64Url(hostNonce32),
    host_sig: toBase64Url(hostSig),
  });

  const finishPayload = await hostSession.decryptJson(finishEnv);
  assert.equal(finishPayload.device_name, "Unit Test Phone");

  const msg = await hostSession.encryptJson({ type: "pong", ts: 777 });
  assert.deepEqual(await clientSession.decryptJson(msg), { type: "pong", ts: 777 });

  // Replay fails
  await assert.rejects(() => clientSession.decryptJson(msg));

  // Direction confusion fails
  await assert.rejects(() => hostSession.decryptJson(msg));

  // Tampered ciphertext fails
  const msg2 = await hostSession.encryptJson({ type: "pong", ts: 888 });
  const raw = fromBase64Url(msg2.ct);
  raw[0] ^= 0xff;
  await assert.rejects(() => clientSession.decryptJson({ ...msg2, ct: toBase64Url(raw) }));
});

test("parsePairingUri accepts fragment URI and rejects non-fragment/insecure relay", () => {
  const ch = "cd".repeat(32);
  const payload = {
    v: 1,
    relay: "https://relay.example.workers.dev/",
    ch,
    hp: toBase64Url(new Uint8Array(65).fill(4)),
    pc: toBase64Url(new Uint8Array(32).fill(9)),
    hn: "Mac",
  };
  const uri = `https://relay.example.workers.dev/#pair=${toBase64Url(TE.encode(JSON.stringify(payload)))}`;
  const parsed = parsePairingUri(uri);
  assert.equal(parsed.relay, "https://relay.example.workers.dev");
  assert.equal(parsed.ch, ch);

  assert.throws(() => parsePairingUri("https://relay.example.workers.dev/?pair=abc"));
  const badHttp = { ...payload, relay: "http://evil.example.com" };
  assert.throws(() =>
    parsePairingUri(`https://evil.example.com/#pair=${toBase64Url(TE.encode(JSON.stringify(badHttp)))}`),
  );

  // Explicit expectedOrigin enforces same-origin relay matching.
  assert.equal(parsePairingUri(uri, "https://relay.example.workers.dev").relay, "https://relay.example.workers.dev");
  assert.throws(() => parsePairingUri(uri, "https://other.example.workers.dev"));
});

test("parallel encryptBytes allocates unique monotonic seq and decryptBytes serializes and bounds MAX_SAFE_INTEGER", async () => {
  const channelId = "12".repeat(32);
  const kH2c = new Uint8Array(32).fill(0x31);
  const kC2h = new Uint8Array(32).fill(0x42);
  const tx = await E2eeSession.createHost({ channelId, kH2c, kC2h, nextRxSeq: 0 });
  const rx = await E2eeSession.createClient({ channelId, kH2c, kC2h, txSeq: 0 });

  const envs = await Promise.all(
    Array.from({ length: 16 }, (_, i) => tx.encryptBytes(TE.encode(`msg-${i}`))),
  );
  assert.deepEqual(
    envs.map((env) => env.seq),
    Array.from({ length: 16 }, (_, i) => i),
  );

  const decrypted = await Promise.all(envs.map((env) => rx.decryptBytes(env)));
  assert.deepEqual(
    decrypted.map((bytes) => new TextDecoder().decode(bytes)),
    Array.from({ length: 16 }, (_, i) => `msg-${i}`),
  );

  // Non-integer and MAX_SAFE_INTEGER sequences are rejected before advancing replay state.
  await assert.rejects(() => rx.decryptBytes({ type: "enc", seq: 16.5, ct: envs[0].ct }));
  await assert.rejects(() =>
    rx.decryptBytes({ type: "enc", seq: Number.MAX_SAFE_INTEGER, ct: envs[0].ct }),
  );
  await assert.rejects(() =>
    rx.decryptBytes({ type: "enc", seq: Number.MAX_SAFE_INTEGER + 1, ct: envs[0].ct }),
  );
});
