import test from "node:test";
import assert from "node:assert/strict";
import worker, { ChannelRelay } from "../src/index.ts";
import { isValidPushEndpoint, sanitizePushSubscription, sendPushTickle } from "../src/webpush.ts";

function createMockDurableEnv(initialNow = 1_000) {
  let nowSec = initialNow;
  const store = new Map();
  const sockets = new Set();

  function makeSocket() {
    let attachment = null;
    const sock = {
      sent: [],
      closed: null,
      readyState: 1,
      tags: [],
      send(data) {
        this.sent.push(JSON.parse(data));
      },
      close(code, reason) {
        // Still listed, as Cloudflare lists a socket until its peer is gone.
        this.closed ??= { code, reason };
        this.readyState = 2;
      },
      serializeAttachment(val) {
        attachment = val;
      },
      deserializeAttachment() {
        return attachment;
      },
    };
    return sock;
  }

  const ctx = {
    storage: {
      async get(key) {
        return store.get(key);
      },
      async put(key, value) {
        store.set(key, value);
      },
    },
    acceptWebSocket(ws, tags = []) {
      ws.tags = tags;
      sockets.add(ws);
    },
    getWebSockets(tag) {
      return [...sockets].filter((ws) => !tag || ws.tags.includes(tag));
    },
  };

  const createdPairs = [];
  const relay = new ChannelRelay(ctx, { CHANNELS: {} }, () => nowSec, () => {
    const serverSocket = makeSocket();
    createdPairs.push(serverSocket);
    return {
      clientSocket: serverSocket,
      serverSocket,
      response: new Response("ws-upgraded", { status: 200 }),
    };
  });

  return {
    relay,
    ctx,
    createdPairs,
    /** The peer is gone: the socket is no longer listed and the object is told. */
    async gone(ws) {
      ws.readyState = 3;
      sockets.delete(ws);
      await relay.webSocketClose(ws);
    },
    setNow(next) {
      nowSec = next;
    },
  };
}

function wsReq(url, headers = {}) {
  return new Request(url, {
    headers: { Upgrade: "websocket", ...headers },
  });
}

test("ChannelRelay enforces host bearer auth, single-use pairing gate, allowlist, and revocation", async () => {
  const ch = "ef".repeat(32);
  const { relay, createdPairs, setNow } = createMockDurableEnv(1_000);

  // Client fails when host is offline
  const offlineRes = await relay.fetch(wsReq(`https://relay.test/ws/client/${ch}?gate=${"11".repeat(32)}`));
  assert.equal(offlineRes.status, 503);

  // Host without valid bearer token is rejected
  const noAuthRes = await relay.fetch(wsReq(`https://relay.test/ws/host/${ch}`));
  assert.equal(noAuthRes.status, 401);

  // First host claim binds SHA-256(token)
  const hostToken = "a".repeat(64);
  const hostRes = await relay.fetch(
    wsReq(`https://relay.test/ws/host/${ch}`, { Authorization: `Bearer ${hostToken}` }),
  );
  assert.equal(hostRes.status, 200);
  const hostWs = createdPairs.at(-1);

  // Wrong host token cannot hijack channel
  const wrongHostRes = await relay.fetch(
    wsReq(`https://relay.test/ws/host/${ch}`, { Authorization: `Bearer ${"b".repeat(64)}` }),
  );
  assert.equal(wrongHostRes.status, 403);

  // Host publishes pairing gate + empty allowlist
  const gateHash = "22".repeat(32);
  const allowHash = "33".repeat(32);
  await relay.webSocketMessage(
    hostWs,
    JSON.stringify({
      type: "relay_policy",
      pairing_gate_hash: gateHash,
      pairing_open_until: 1_300,
      allowed_client_hashes: [],
    }),
  );

  // Wrong gate fails
  const badGateRes = await relay.fetch(
    wsReq(`https://relay.test/ws/client/${ch}?gate=${"44".repeat(32)}`),
  );
  assert.equal(badGateRes.status, 403);

  // Valid single-use gate connects and notifies host
  const clientRes = await relay.fetch(wsReq(`https://relay.test/ws/client/${ch}?gate=${gateHash}`));
  assert.equal(clientRes.status, 200);
  const client1 = createdPairs.at(-1);
  assert.equal(hostWs.sent.at(-1).type, "peer_connected");
  const peerId = hostWs.sent.at(-1).peer_id;

  // Second client using same single-use gate is rejected
  const replayGateRes = await relay.fetch(
    wsReq(`https://relay.test/ws/client/${ch}?gate=${gateHash}`),
  );
  assert.equal(replayGateRes.status, 403);

  // Blind frame relay: client -> host -> client
  await relay.webSocketMessage(client1, JSON.stringify({ type: "hello", v: 1 }));
  assert.deepEqual(hostWs.sent.at(-1), {
    type: "peer_frame",
    peer_id: peerId,
    frame: { type: "hello", v: 1 },
  });

  await relay.webSocketMessage(
    hostWs,
    JSON.stringify({
      type: "peer_frame",
      peer_id: peerId,
      frame: { type: "server_hello", host_nonce: "ok" },
    }),
  );
  assert.deepEqual(client1.sent.at(-1), { type: "server_hello", host_nonce: "ok" });

  // Oversized client frame (> 64 KiB) closes socket with 1009
  const bigFrame = JSON.stringify({ type: "enc", payload: "x".repeat(66_000) });
  await relay.webSocketMessage(client1, bigFrame);
  assert.equal(client1.closed?.code, 1009);

  // Allowlisted reconnect works even without gate
  await relay.webSocketMessage(
    hostWs,
    JSON.stringify({
      type: "relay_policy",
      pairing_gate_hash: null,
      pairing_open_until: 0,
      allowed_client_hashes: [allowHash],
    }),
  );
  const resumedRes = await relay.fetch(
    wsReq(`https://relay.test/ws/client/${ch}?allow=${allowHash}`),
  );
  assert.equal(resumedRes.status, 200);
  const client2 = createdPairs.at(-1);

  // Revoking allowHash closes active client2 socket immediately
  await relay.webSocketMessage(
    hostWs,
    JSON.stringify({
      type: "relay_policy",
      pairing_gate_hash: null,
      pairing_open_until: 0,
      allowed_client_hashes: [],
    }),
  );
  assert.equal(client2.closed?.code, 4001);

  // Expired pairing gate rejected
  await relay.webSocketMessage(
    hostWs,
    JSON.stringify({
      type: "relay_policy",
      pairing_gate_hash: gateHash,
      pairing_open_until: 1_500,
      allowed_client_hashes: [],
    }),
  );
  setNow(1_501);
  const expiredRes = await relay.fetch(
    wsReq(`https://relay.test/ws/client/${ch}?gate=${gateHash}`),
  );
  assert.equal(expiredRes.status, 403);
});

test("Worker router checks deploy token on /ws/host and sets strict CSP headers", async () => {
  const ch = "01".repeat(32);
  let forwardedUrl = null;
  const mockEnv = {
    SITE_AUTH_ALLOW_OPEN: "true",
    RELAY_DEPLOY_TOKEN: "secret-deploy-token",
    VAPID_PUBLIC_KEY: "test-vapid-key",
    CHANNELS: {
      idFromName(name) {
        return name;
      },
      get() {
        return {
          async fetch(req) {
            forwardedUrl = req.url;
            return new Response("forwarded", { status: 200 });
          },
        };
      },
    },
  };

  const health = await worker.fetch(new Request("https://relay.test/api/health"), mockEnv);
  assert.equal(health.status, 200);
  assert.ok(health.headers.get("Content-Security-Policy")?.includes("default-src 'self'"));

  const denied = await worker.fetch(
    wsReq(`https://relay.test/ws/host/${ch}`, { Authorization: `Bearer ${"a".repeat(64)}` }),
    mockEnv,
  );
  assert.equal(denied.status, 403);

  const allowed = await worker.fetch(
    wsReq(`https://relay.test/ws/host/${ch}`, {
      Authorization: `Bearer ${"a".repeat(64)}`,
      "X-Operon-Relay-Token": "secret-deploy-token",
    }),
    mockEnv,
  );
  assert.equal(allowed.status, 200);
  assert.equal(forwardedUrl, `https://relay.test/ws/host/${ch}`);
});

/** A channel whose host has let one phone in. */
async function connectedChannel() {
  const ch = "ab".repeat(32);
  const allow = "33".repeat(32);
  const env = createMockDurableEnv();
  const connectHost = async () => {
    const res = await env.relay.fetch(
      wsReq(`https://relay.test/ws/host/${ch}`, { Authorization: `Bearer ${"a".repeat(64)}` }),
    );
    assert.equal(res.status, 200);
    return env.createdPairs.at(-1);
  };
  const connectClient = () =>
    env.relay.fetch(wsReq(`https://relay.test/ws/client/${ch}?allow=${allow}`));
  const host = await connectHost();
  await env.relay.webSocketMessage(
    host,
    JSON.stringify({ type: "relay_policy", allowed_client_hashes: [allow] }),
  );
  assert.equal((await connectClient()).status, 200);
  return { ...env, host, phone: env.createdPairs.at(-1), connectHost, connectClient };
}

test("a host that comes back sends its old clients to reconnect, and only those", async () => {
  const { host, phone, connectHost, connectClient, createdPairs, gone } = await connectedChannel();
  const next = await connectHost();
  assert.equal(host.closed?.code, 4000);
  // Not 4001: that is the code of a client the host sent away.
  assert.equal(phone.closed?.code, 1012);

  assert.equal((await connectClient()).status, 200);
  const back = createdPairs.at(-1);
  assert.equal(next.sent.at(-1).type, "peer_connected");
  // The old connection is reported gone only now, after its replacement.
  await gone(host);
  assert.equal(back.closed, null);
});

test("a host connection that is closing is not the host", async () => {
  const { relay, host, phone, connectClient } = await connectedChannel();
  host.close(1000, "bye");
  assert.equal((await connectClient()).status, 503);
  const sent = host.sent.length;
  await relay.webSocketMessage(phone, JSON.stringify({ type: "enc", v: 1 }));
  assert.equal(host.sent.length, sent);
  assert.equal(phone.closed?.code, 1013);
});

test("Web Push SSRF allowlist, subscription sanitization, and redirect refusal", async () => {
  // Valid standard Web Push endpoints pass
  assert.equal(isValidPushEndpoint("https://web.push.apple.com/QAbc123"), true);
  assert.equal(isValidPushEndpoint("https://updates.push.services.mozilla.com/wpush/v2/abc"), true);
  assert.equal(isValidPushEndpoint("https://fcm.googleapis.com/fcm/send/abc"), true);
  assert.equal(isValidPushEndpoint("https://wns2-bl2p.notify.windows.com/w/?token=abc"), true);

  // SSRF / smuggling endpoints are rejected
  for (const bad of [
    "http://fcm.googleapis.com/fcm/send/abc",
    "https://evil.example/hook",
    "https://127.0.0.1/internal",
    "https://169.254.169.254/latest/meta-data/",
    "https://[::1]/internal",
    "https://localhost/internal",
    "https://user:pass@" + "fcm.googleapis.com/fcm/send/abc",
    "https://fcm.googleapis.com:8443/fcm/send/abc",
    "https://fcm.googleapis.com.evil.example/send",
    "https://fcm.googleapis.com/send\r\nX-Injected: 1",
  ]) {
    assert.equal(isValidPushEndpoint(bad), false, `expected rejected push endpoint: ${bad}`);
  }

  // Extra fields stripped and invalid keys rejected
  const clean = sanitizePushSubscription({
    endpoint: "https://fcm.googleapis.com/fcm/send/test",
    expirationTime: null,
    keys: { p256dh: "BNcRdreALRFXTkOOUHK1EtK2wtaz5Ry4YfYCA_0QTpQ", auth: "tBHItJI5svbpez7KI4CCXg", extra: "drop" },
    bloat: "x".repeat(10_000),
  });
  assert.deepEqual(clean, {
    endpoint: "https://fcm.googleapis.com/fcm/send/test",
    expirationTime: null,
    keys: { p256dh: "BNcRdreALRFXTkOOUHK1EtK2wtaz5Ry4YfYCA_0QTpQ", auth: "tBHItJI5svbpez7KI4CCXg" },
  });
  assert.equal(
    sanitizePushSubscription({
      endpoint: "https://fcm.googleapis.com/fcm/send/test",
      keys: { p256dh: "bad key with spaces" },
    }),
    null,
  );
  assert.equal(sanitizePushSubscription({ endpoint: "https://evil.example/hook" }), null);

  // sendPushTickle sends redirect: "error" and rejects untrusted hosts before signing
  const keyPair = await crypto.subtle.generateKey({ name: "ECDSA", namedCurve: "P-256" }, true, ["sign", "verify"]);
  const jwk = await crypto.subtle.exportKey("jwk", keyPair.privateKey);
  let capturedInit = null;
  const vapidConfig = {
    subject: "mailto:admin@example.com",
    publicKeyB64Url: "BTestPublicKey",
    privateKeyRawOrJwk: JSON.stringify(jwk),
  };
  const outcome = await sendPushTickle(
    { endpoint: "https://fcm.googleapis.com/fcm/send/test" },
    vapidConfig,
    async (_url, init) => {
      capturedInit = init;
      return new Response(null, { status: 201 });
    },
  );
  assert.equal(outcome, "ok");
  assert.equal(capturedInit?.redirect, "error");
  assert.ok(capturedInit?.signal);

  const blocked = await sendPushTickle(
    { endpoint: "https://evil.example/hook" },
    vapidConfig,
    async () => {
      throw new Error("fetch must not be called for disallowed endpoint");
    },
  );
  assert.equal(blocked, "gone");
});

test("relay_policy Kill Switch closes active pairedViaGate sockets", async () => {
  const ch = "cc".repeat(32);
  const gateHash = "55".repeat(32);
  const { relay, createdPairs } = createMockDurableEnv(1_000);

  await relay.fetch(wsReq(`https://relay.test/ws/host/${ch}`, { Authorization: `Bearer ${"a".repeat(64)}` }));
  const hostWs = createdPairs.at(-1);

  await relay.webSocketMessage(
    hostWs,
    JSON.stringify({
      type: "relay_policy",
      pairing_gate_hash: gateHash,
      pairing_open_until: 1_300,
      allowed_client_hashes: [],
    }),
  );

  const pairRes = await relay.fetch(wsReq(`https://relay.test/ws/client/${ch}?gate=${gateHash}`));
  assert.equal(pairRes.status, 200);
  const pairingClient = createdPairs.at(-1);

  // Clearing both allowlist and pairing gate closes lingering pairedViaGate socket
  await relay.webSocketMessage(
    hostWs,
    JSON.stringify({
      type: "relay_policy",
      pairing_gate_hash: null,
      pairing_open_until: 0,
      allowed_client_hashes: [],
    }),
  );
  assert.equal(pairingClient.closed?.code, 4001);
});
