import test from "node:test";
import assert from "node:assert/strict";
import worker, { ChannelRelay } from "../src/index.ts";

function createMockDurableEnv(initialNow = 1_000) {
  let nowSec = initialNow;
  const store = new Map();
  const sockets = new Set();

  function makeSocket() {
    let attachment = null;
    const sock = {
      sent: [],
      closed: null,
      tags: [],
      send(data) {
        this.sent.push(JSON.parse(data));
      },
      close(code, reason) {
        this.closed = { code, reason };
        sockets.delete(this);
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
