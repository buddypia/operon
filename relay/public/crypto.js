const PROTOCOL_VERSION = 1;
const TE = new TextEncoder();
const TD = new TextDecoder();

export function toBase64Url(bytes) {
  let bin = "";
  for (let i = 0; i < bytes.length; i += 1) {
    bin += String.fromCharCode(bytes[i]);
  }
  return btoa(bin).replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/g, "");
}

export function fromBase64Url(raw) {
  const padded = raw.replace(/-/g, "+").replace(/_/g, "/") + "===".slice((raw.length + 3) % 4);
  const bin = atob(padded);
  const out = new Uint8Array(bin.length);
  for (let i = 0; i < bin.length; i += 1) {
    out[i] = bin.charCodeAt(i);
  }
  return out;
}

export function hexEncode(bytes) {
  let out = "";
  for (let i = 0; i < bytes.length; i += 1) {
    out += bytes[i].toString(16).padStart(2, "0");
  }
  return out;
}

export function hexDecode(hex) {
  if (hex.length % 2 !== 0) throw new Error("invalid hex length");
  const out = new Uint8Array(hex.length / 2);
  for (let i = 0; i < out.length; i += 1) {
    out[i] = parseInt(hex.slice(i * 2, i * 2 + 2), 16);
  }
  return out;
}

export function concatBytes(parts) {
  let total = 0;
  for (const p of parts) total += p.length;
  const out = new Uint8Array(total);
  let off = 0;
  for (const p of parts) {
    out.set(p, off);
    off += p.length;
  }
  return out;
}

export async function sha256Bytes(parts) {
  const digest = await crypto.subtle.digest("SHA-256", concatBytes(parts));
  return new Uint8Array(digest);
}

export async function sha256Hex(parts) {
  return hexEncode(await sha256Bytes(parts));
}

export async function pairingGateHash(pairingCode32) {
  return sha256Hex([TE.encode("operon-relay-gate-v1:"), pairingCode32]);
}

export async function clientAllowHash(clientPub65) {
  return sha256Hex([TE.encode("operon-relay-client-v1:"), clientPub65]);
}

export function validateRelayOrigin(raw) {
  const trimmed = raw.trim().replace(/\/+$/, "");
  const url = new URL(trimmed);
  const loopback = ["127.0.0.1", "localhost", "[::1]"].includes(url.hostname);
  if (url.protocol !== "https:" && !(url.protocol === "http:" && loopback)) {
    throw new Error("Relay URL must use https:// (or http:// on loopback)");
  }
  if (url.search || url.hash || url.username || url.password) {
    throw new Error("Relay URL cannot contain credentials, query, or hash");
  }
  return url.origin;
}

export function parsePairingUri(uri, expectedOrigin = typeof location !== "undefined" ? location.origin : null) {
  const hashIdx = uri.indexOf("#");
  if (hashIdx === -1) throw new Error("Pairing link is missing #pair= fragment");
  const fragment = uri.slice(hashIdx + 1);
  if (!fragment.startsWith("pair=")) throw new Error("Invalid pairing fragment prefix");
  const encoded = fragment.slice(5);
  const payload = JSON.parse(TD.decode(fromBase64Url(encoded)));
  if (payload.v !== PROTOCOL_VERSION) {
    throw new Error(`Unsupported protocol version ${payload.v}`);
  }
  payload.relay = validateRelayOrigin(payload.relay);
  if (expectedOrigin && expectedOrigin !== "null" && payload.relay !== expectedOrigin) {
    throw new Error("Pairing link relay origin does not match current origin");
  }
  if (!/^[0-9a-f]{64}$/i.test(payload.ch || "")) {
    throw new Error("Invalid channel ID in pairing link");
  }
  payload.ch = payload.ch.toLowerCase();
  return payload;
}

export async function computeTranscriptT1({
  channelId,
  hostPub65,
  clientId,
  clientPub65,
  clientEphPub65,
  clientNonce32,
  hostEphPub65,
  hostNonce32,
  mode,
}) {
  return sha256Bytes([
    TE.encode("operon-e2ee-v1\0"),
    TE.encode(channelId),
    new Uint8Array([0]),
    hostPub65,
    TE.encode(clientId),
    new Uint8Array([0]),
    clientPub65,
    clientEphPub65,
    clientNonce32,
    hostEphPub65,
    hostNonce32,
    TE.encode(mode),
  ]);
}

export async function computeClientFinishMessage(t1) {
  return sha256Bytes([TE.encode("operon-client-finish-v1\0"), t1]);
}

export async function computePairProof(pairingCode32, t1) {
  const key = await crypto.subtle.importKey(
    "raw",
    pairingCode32,
    { name: "HMAC", hash: "SHA-256" },
    false,
    ["sign"],
  );
  const mac = await crypto.subtle.sign(
    "HMAC",
    key,
    concatBytes([TE.encode("operon-pair-proof-v1\0"), t1]),
  );
  return new Uint8Array(mac);
}

/**
 * The secret a pairing leaves on both sides, as an HMAC key this page can use
 * but not read. It depends on the pairing code, which only the QR code carries,
 * so breaking the P-256 exchange later does not open a recorded reconnect.
 */
export async function deriveResumeKey(t1, sharedSecret32, pairingCode32) {
  const ikm = concatBytes([sharedSecret32, pairingCode32]);
  try {
    const baseKey = await crypto.subtle.importKey("raw", ikm, "HKDF", false, ["deriveKey"]);
    return await crypto.subtle.deriveKey(
      { name: "HKDF", hash: "SHA-256", salt: t1, info: TE.encode("operon-resume-v1") },
      baseKey,
      { name: "HMAC", hash: "SHA-256", length: 256 },
      false,
      ["sign"],
    );
  } finally {
    ikm.fill(0);
  }
}

/** What the resume key adds to one session's keys. */
export async function computeResumeMix(resumeKey, t1) {
  const mac = await crypto.subtle.sign(
    "HMAC",
    resumeKey,
    concatBytes([TE.encode("operon-resume-mix-v1\0"), t1]),
  );
  return new Uint8Array(mac);
}

/** `mixedIn32` is the pairing code when pairing, and the resume mix when a session has one. */
export async function deriveSessionKeys(t1, sharedSecret32, mixedIn32 = null) {
  const ikm = mixedIn32 ? concatBytes([sharedSecret32, mixedIn32]) : new Uint8Array(sharedSecret32);
  try {
    const baseKey = await crypto.subtle.importKey("raw", ikm, "HKDF", false, ["deriveBits"]);
    const h2cBits = await crypto.subtle.deriveBits(
      { name: "HKDF", hash: "SHA-256", salt: t1, info: TE.encode("operon-h2c-v1") },
      baseKey,
      256,
    );
    const c2hBits = await crypto.subtle.deriveBits(
      { name: "HKDF", hash: "SHA-256", salt: t1, info: TE.encode("operon-c2h-v1") },
      baseKey,
      256,
    );
    return {
      kH2c: new Uint8Array(h2cBits),
      kC2h: new Uint8Array(c2hBits),
    };
  } finally {
    ikm.fill(0);
  }
}

function buildNonce(dirTag, seq) {
  const nonce = new Uint8Array(12);
  nonce[0] = dirTag;
  const view = new DataView(nonce.buffer);
  view.setBigUint64(4, BigInt(seq), false);
  return nonce;
}

function buildAad(channelId, dirLabel, seq) {
  return TE.encode(`operon-v1:${dirLabel}:${channelId}:${seq}`);
}

export class E2eeSession {
  constructor({ channelId, txKey, rxKey, txDir, rxDir, txSeq = 0, nextRxSeq = 0 }) {
    this.channelId = channelId;
    this.txKey = txKey;
    this.rxKey = rxKey;
    this.txDir = txDir; // { tag: 1|2, label: "h2c"|"c2h" }
    this.rxDir = rxDir;
    this.txSeq = txSeq;
    this.nextRxSeq = nextRxSeq;
    this._txChain = Promise.resolve();
    this._rxChain = Promise.resolve();
  }

  static async createClient({ channelId, kH2c, kC2h, txSeq = 0 }) {
    const txKey = await crypto.subtle.importKey("raw", kC2h, "AES-GCM", false, ["encrypt"]);
    const rxKey = await crypto.subtle.importKey("raw", kH2c, "AES-GCM", false, ["decrypt"]);
    return new E2eeSession({
      channelId,
      txKey,
      rxKey,
      txDir: { tag: 2, label: "c2h" },
      rxDir: { tag: 1, label: "h2c" },
      txSeq,
      nextRxSeq: 0,
    });
  }

  static async createHost({ channelId, kH2c, kC2h, nextRxSeq = 0 }) {
    const txKey = await crypto.subtle.importKey("raw", kH2c, "AES-GCM", false, ["encrypt"]);
    const rxKey = await crypto.subtle.importKey("raw", kC2h, "AES-GCM", false, ["decrypt"]);
    return new E2eeSession({
      channelId,
      txKey,
      rxKey,
      txDir: { tag: 1, label: "h2c" },
      rxDir: { tag: 2, label: "c2h" },
      txSeq: 0,
      nextRxSeq,
    });
  }

  encryptBytes(plaintext) {
    if (!Number.isSafeInteger(this.txSeq) || this.txSeq < 0 || this.txSeq >= Number.MAX_SAFE_INTEGER) {
      return Promise.reject(new Error("TX sequence counter overflow"));
    }
    // Allocate the nonce sequence synchronously before any await so concurrent
    // callers can never share an AES-GCM nonce.
    const seq = this.txSeq;
    this.txSeq += 1;
    const iv = buildNonce(this.txDir.tag, seq);
    const additionalData = buildAad(this.channelId, this.txDir.label, seq);
    const run = async () => {
      const ct = await crypto.subtle.encrypt(
        { name: "AES-GCM", iv, additionalData, tagLength: 128 },
        this.txKey,
        plaintext,
      );
      return { type: "enc", seq, ct: toBase64Url(new Uint8Array(ct)) };
    };
    const next = this._txChain.then(run, run);
    this._txChain = next.catch(() => {});
    return next;
  }

  async encryptJson(obj) {
    return this.encryptBytes(TE.encode(JSON.stringify(obj)));
  }

  decryptBytes(env) {
    const run = async () => {
      if (
        !env ||
        env.type !== "enc" ||
        typeof env.seq !== "number" ||
        !Number.isSafeInteger(env.seq) ||
        env.seq < 0 ||
        env.seq >= Number.MAX_SAFE_INTEGER ||
        env.seq < this.nextRxSeq
      ) {
        throw new Error("Replay or out-of-order frame");
      }
      const iv = buildNonce(this.rxDir.tag, env.seq);
      const additionalData = buildAad(this.channelId, this.rxDir.label, env.seq);
      const ct = fromBase64Url(env.ct);
      const pt = await crypto.subtle.decrypt(
        { name: "AES-GCM", iv, additionalData, tagLength: 128 },
        this.rxKey,
        ct,
      );
      this.nextRxSeq = env.seq + 1;
      return new Uint8Array(pt);
    };
    const next = this._rxChain.then(run, run);
    this._rxChain = next.catch(() => {});
    return next;
  }

  async decryptJson(env) {
    const pt = await this.decryptBytes(env);
    return JSON.parse(TD.decode(pt));
  }
}

export async function generateClientIdentityKeypair(extractable = false) {
  const pair = await crypto.subtle.generateKey(
    { name: "ECDSA", namedCurve: "P-256" },
    extractable,
    ["sign", "verify"],
  );
  const publicKeyBytes = new Uint8Array(await crypto.subtle.exportKey("raw", pair.publicKey));
  return {
    privateKey: pair.privateKey,
    publicKey: pair.publicKey,
    publicKeyBytes,
    publicKeyB64: toBase64Url(publicKeyBytes),
  };
}

export async function startClientHandshake({
  channelId,
  hostPub65,
  clientId,
  clientPrivateKey,
  clientPub65,
  mode,
  pairingCode32 = null,
  deviceName = "Mobile Browser",
  resumeKey = null,
  ephemeralPair = null,
  clientNonce = null,
}) {
  const eph =
    ephemeralPair ??
    (await crypto.subtle.generateKey({ name: "ECDH", namedCurve: "P-256" }, false, ["deriveBits"]));
  const clientEphPub65 = new Uint8Array(await crypto.subtle.exportKey("raw", eph.publicKey));
  const nonce32 = clientNonce ?? crypto.getRandomValues(new Uint8Array(32));

  const hello = {
    type: "hello",
    v: PROTOCOL_VERSION,
    client_id: clientId,
    client_pub: toBase64Url(clientPub65),
    client_eph_pub: toBase64Url(clientEphPub65),
    client_nonce: toBase64Url(nonce32),
    mode,
    device_name: deviceName,
  };
  // Pairing: this client can keep a resume key. Session: it holds one.
  if (mode === "pair" || resumeKey) hello.resume = true;

  return {
    hello,
    async finish(serverHello) {
      if (!serverHello || serverHello.type !== "server_hello") {
        throw new Error("Unexpected server_hello frame");
      }
      const hostEphPub65 = fromBase64Url(serverHello.host_eph_pub);
      const hostNonce32 = fromBase64Url(serverHello.host_nonce);
      const hostSig64 = fromBase64Url(serverHello.host_sig);
      if (hostEphPub65.length !== 65 || hostNonce32.length !== 32 || hostSig64.length !== 64) {
        throw new Error("Invalid server_hello key or nonce length");
      }

      const t1 = await computeTranscriptT1({
        channelId,
        hostPub65,
        clientId,
        clientPub65,
        clientEphPub65,
        clientNonce32: nonce32,
        hostEphPub65,
        hostNonce32,
        mode,
      });

      const hostVerifyKey = await crypto.subtle.importKey(
        "raw",
        hostPub65,
        { name: "ECDSA", namedCurve: "P-256" },
        false,
        ["verify"],
      );
      const hostSigOk = await crypto.subtle.verify(
        { name: "ECDSA", hash: "SHA-256" },
        hostVerifyKey,
        hostSig64,
        t1,
      );
      if (!hostSigOk) {
        throw new Error("Host identity signature verification failed");
      }

      const hostEphPubKey = await crypto.subtle.importKey(
        "raw",
        hostEphPub65,
        { name: "ECDH", namedCurve: "P-256" },
        false,
        [],
      );
      const sharedBytes = new Uint8Array(
        await crypto.subtle.deriveBits(
          { name: "ECDH", public: hostEphPubKey },
          eph.privateKey,
          256,
        ),
      );
      let kH2c;
      let kC2h;
      let newResumeKey = null;
      let resumeMix = null;
      try {
        if (mode === "session" && resumeKey) {
          resumeMix = await computeResumeMix(resumeKey, t1);
        }
        ({ kH2c, kC2h } = await deriveSessionKeys(
          t1,
          sharedBytes,
          mode === "pair" ? pairingCode32 : resumeMix,
        ));
        // An older Mac does not answer the offer, and would not know the key.
        if (mode === "pair" && pairingCode32 && serverHello.resume === true) {
          newResumeKey = await deriveResumeKey(t1, sharedBytes, pairingCode32);
        }
      } finally {
        sharedBytes.fill(0);
        resumeMix?.fill(0);
      }

      let session;
      try {
        session = await E2eeSession.createClient({ channelId, kH2c, kC2h, txSeq: 0 });
      } finally {
        kH2c.fill(0);
        kC2h.fill(0);
      }
      const finishMsg = await computeClientFinishMessage(t1);
      const clientSigBuf = await crypto.subtle.sign(
        { name: "ECDSA", hash: "SHA-256" },
        clientPrivateKey,
        finishMsg,
      );
      const pairProof =
        mode === "pair" && pairingCode32
          ? toBase64Url(await computePairProof(pairingCode32, t1))
          : null;

      const finish = {
        client_sig: toBase64Url(new Uint8Array(clientSigBuf)),
        pair_proof: pairProof,
        device_name: deviceName,
      };
      // Encrypted, so the Mac learns here if a relay changed either hello.
      if (mode === "pair") finish.resume = newResumeKey !== null;
      const finishEnv = await session.encryptJson(finish);

      return { finishEnv, session, resumeKey: newResumeKey };
    },
  };
}

// IndexedDB persistence for non-extractable ECDSA P-256 client identity key.
const IDB_NAME = "operon-remote-v1";
const IDB_STORE = "state";

function openDb() {
  return new Promise((resolve, reject) => {
    const req = indexedDB.open(IDB_NAME, 1);
    req.onupgradeneeded = () => {
      const db = req.result;
      if (!db.objectStoreNames.contains(IDB_STORE)) {
        db.createObjectStore(IDB_STORE);
      }
    };
    req.onsuccess = () => resolve(req.result);
    req.onerror = () => reject(req.error);
  });
}

async function idbGet(key) {
  const db = await openDb();
  return new Promise((resolve, reject) => {
    const tx = db.transaction(IDB_STORE, "readonly");
    const req = tx.objectStore(IDB_STORE).get(key);
    req.onsuccess = () => resolve(req.result ?? null);
    req.onerror = () => reject(req.error);
  });
}

async function idbSet(key, value) {
  const db = await openDb();
  return new Promise((resolve, reject) => {
    const tx = db.transaction(IDB_STORE, "readwrite");
    tx.objectStore(IDB_STORE).put(value, key);
    tx.oncomplete = () => resolve();
    tx.onerror = () => reject(tx.error);
  });
}

export async function idbDelete(key) {
  const db = await openDb();
  return new Promise((resolve, reject) => {
    const tx = db.transaction(IDB_STORE, "readwrite");
    tx.objectStore(IDB_STORE).delete(key);
    tx.oncomplete = () => resolve();
    tx.onerror = () => reject(tx.error);
  });
}

export async function loadOrCreateDeviceIdentity() {
  const existing = await idbGet("client_identity");
  if (existing && existing.clientId && existing.privateKey && existing.publicKeyBytes) {
    return existing;
  }
  const clientId = crypto.randomUUID();
  const generated = await generateClientIdentityKeypair(false);
  const record = {
    clientId,
    privateKey: generated.privateKey,
    publicKeyBytes: generated.publicKeyBytes,
    publicKeyB64: generated.publicKeyB64,
    allowHash: await clientAllowHash(generated.publicKeyBytes),
  };
  await idbSet("client_identity", record);
  return record;
}

export async function loadPairedHost() {
  return idbGet("paired_host");
}

export async function savePairedHost(hostRecord) {
  return idbSet("paired_host", hostRecord);
}

export async function clearPairedHost() {
  return idbDelete("paired_host");
}
