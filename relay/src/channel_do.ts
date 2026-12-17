import { isValidPushEndpoint, sendPushTickle, type WebPushSubscription } from "./webpush.ts";

export interface Env {
  CHANNELS: DurableObjectNamespace;
  ASSETS?: Fetcher;
  RELAY_DEPLOY_TOKEN?: string;
  VAPID_PUBLIC_KEY?: string;
  VAPID_PRIVATE_KEY?: string;
  VAPID_SUBJECT?: string;
}

export interface SocketAttachment {
  role: "host" | "client";
  peerId?: string;
  allowHash?: string;
  pairedViaGate?: boolean;
}

export const MAX_RELAY_FRAME_BYTES = 65_536;
export const MAX_CLIENTS_PER_CHANNEL = 8;
const PUSH_COOLDOWN_SEC = 15;
const STORAGE_HOST_TOKEN_HASH = "host_token_hash";
const STORAGE_ALLOWED_HASHES = "allowed_client_hashes";
const STORAGE_PAIR_GATE_HASH = "pairing_gate_hash";
const STORAGE_PAIR_OPEN_UNTIL = "pairing_open_until";
const STORAGE_PUSH_SUBS = "push_subscriptions";
const STORAGE_LAST_PUSH_AT = "last_push_at";

async function sha256Hex(input: string): Promise<string> {
  const digest = await crypto.subtle.digest("SHA-256", new TextEncoder().encode(input));
  const bytes = new Uint8Array(digest);
  let out = "";
  for (let i = 0; i < bytes.length; i += 1) {
    out += bytes[i].toString(16).padStart(2, "0");
  }
  return out;
}

export function constantTimeEqualHex(a: string, b: string): boolean {
  if (a.length !== b.length) {
    return false;
  }
  let diff = 0;
  for (let i = 0; i < a.length; i += 1) {
    diff |= a.charCodeAt(i) ^ b.charCodeAt(i);
  }
  return diff === 0;
}

function jsonResponse(body: unknown, status = 200): Response {
  return new Response(JSON.stringify(body), {
    status,
    headers: {
      "Content-Type": "application/json; charset=utf-8",
      "Cache-Control": "no-store",
    },
  });
}

function parseBearerToken(header: string | null): string | null {
  if (!header) {
    return null;
  }
  const match = /^Bearer\s+([A-Za-z0-9._~+/-]+)\s*$/i.exec(header);
  return match ? match[1] : null;
}

function isHex64(value: string | null): value is string {
  return typeof value === "string" && /^[0-9a-f]{64}$/i.test(value);
}

function utf8ByteLength(text: string): number {
  return new TextEncoder().encode(text).byteLength;
}

export interface DurableSocketHandle {
  accept?: () => void;
  send(data: string): void;
  close(code?: number, reason?: string): void;
  serializeAttachment(value: unknown): void;
  deserializeAttachment(): unknown;
}

export interface ChannelStorageLike {
  get<T = unknown>(key: string): Promise<T | undefined>;
  put<T = unknown>(key: string, value: T): Promise<void>;
}

export interface ChannelContextLike {
  storage: ChannelStorageLike;
  acceptWebSocket(ws: DurableSocketHandle, tags?: string[]): void;
  getWebSockets(tag?: string): DurableSocketHandle[];
}

export interface UpgradePair {
  clientSocket: unknown;
  serverSocket: DurableSocketHandle;
  response: Response;
}

export class ChannelRelay {
  private readonly ctx: ChannelContextLike;
  private readonly env: Env;
  private readonly nowSecFn: () => number;
  private readonly upgradeFactory: () => UpgradePair;

  constructor(
    ctx: ChannelContextLike | DurableObjectState,
    env: Env,
    nowSecFn: () => number = () => Math.floor(Date.now() / 1000),
    upgradeFactory?: () => UpgradePair,
  ) {
    this.ctx = ctx as unknown as ChannelContextLike;
    this.env = env;
    this.nowSecFn = nowSecFn;
    this.upgradeFactory =
      upgradeFactory ??
      (() => {
        const pair = new WebSocketPair();
        const [clientSide, serverSide] = Object.values(pair);
        return {
          clientSocket: clientSide,
          serverSocket: serverSide as unknown as DurableSocketHandle,
          response: new Response(null, { status: 101, webSocket: clientSide }),
        };
      });
  }

  private getSocketsByRole(role: "host" | "client"): DurableSocketHandle[] {
    return this.ctx.getWebSockets(role);
  }

  private findHostSocket(): DurableSocketHandle | null {
    const hosts = this.getSocketsByRole("host");
    return hosts.length > 0 ? hosts[hosts.length - 1] : null;
  }

  private findClientSocket(peerId: string): DurableSocketHandle | null {
    const tagged = this.ctx.getWebSockets(`peer:${peerId}`);
    return tagged.length > 0 ? tagged[0] : null;
  }

  private safeSend(ws: DurableSocketHandle, payload: unknown): boolean {
    try {
      ws.send(JSON.stringify(payload));
      return true;
    } catch {
      return false;
    }
  }

  async fetch(request: Request): Promise<Response> {
    const url = new URL(request.url);
    if (request.method === "POST" && url.pathname === "/push/subscribe") {
      return this.handlePushSubscribe(request);
    }

    if (request.headers.get("Upgrade")?.toLowerCase() !== "websocket") {
      return jsonResponse({ error: "Expected WebSocket upgrade" }, 426);
    }

    if (/^\/ws\/host\/[0-9a-f]{64}$/i.test(url.pathname) || url.pathname === "/host") {
      return this.handleHostUpgrade(request);
    }
    if (/^\/ws\/client\/[0-9a-f]{64}$/i.test(url.pathname) || url.pathname === "/client") {
      return this.handleClientUpgrade(request, url);
    }
    return jsonResponse({ error: "Not found" }, 404);
  }

  private async handleHostUpgrade(request: Request): Promise<Response> {
    const token = parseBearerToken(request.headers.get("Authorization"));
    if (!token || token.length < 32) {
      return jsonResponse({ error: "Missing or invalid host bearer token" }, 401);
    }

    const tokenHash = await sha256Hex(`operon-host-auth-v1:${token}`);
    const existingHash = await this.ctx.storage.get<string>(STORAGE_HOST_TOKEN_HASH);
    if (existingHash) {
      if (!constantTimeEqualHex(existingHash, tokenHash)) {
        return jsonResponse({ error: "Host token mismatch" }, 403);
      }
    } else {
      await this.ctx.storage.put(STORAGE_HOST_TOKEN_HASH, tokenHash);
    }

    for (const prevHost of this.getSocketsByRole("host")) {
      try {
        prevHost.close(4000, "Replaced by new host connection");
      } catch {
        // Ignore already-closed sockets.
      }
    }

    const { serverSocket, response } = this.upgradeFactory();
    const attachment: SocketAttachment = { role: "host" };
    serverSocket.serializeAttachment(attachment);
    this.ctx.acceptWebSocket(serverSocket, ["host"]);

    return response;
  }

  private async handleClientUpgrade(_request: Request, url: URL): Promise<Response> {
    const hostWs = this.findHostSocket();
    if (!hostWs) {
      return jsonResponse({ error: "Host Mac is currently offline" }, 503);
    }

    const existingClients = this.getSocketsByRole("client");
    if (existingClients.length >= MAX_CLIENTS_PER_CHANNEL) {
      return jsonResponse({ error: "Channel client limit reached" }, 429);
    }

    const gate = url.searchParams.get("gate")?.toLowerCase() ?? null;
    const allow = url.searchParams.get("allow")?.toLowerCase() ?? null;
    const nowSec = this.nowSecFn();

    let authorized = false;
    let pairedViaGate = false;

    const storedGate = await this.ctx.storage.get<string>(STORAGE_PAIR_GATE_HASH);
    const openUntil = (await this.ctx.storage.get<number>(STORAGE_PAIR_OPEN_UNTIL)) ?? 0;
    if (
      isHex64(gate) &&
      storedGate &&
      nowSec <= openUntil &&
      constantTimeEqualHex(storedGate, gate)
    ) {
      authorized = true;
      pairedViaGate = true;
      await this.ctx.storage.put(STORAGE_PAIR_GATE_HASH, "");
      await this.ctx.storage.put(STORAGE_PAIR_OPEN_UNTIL, 0);
    } else if (isHex64(allow)) {
      const allowed = (await this.ctx.storage.get<string[]>(STORAGE_ALLOWED_HASHES)) ?? [];
      if (allowed.some((entry) => constantTimeEqualHex(entry.toLowerCase(), allow))) {
        authorized = true;
      }
    }

    if (!authorized) {
      return jsonResponse({ error: "Unauthorized peer credential" }, 403);
    }

    const peerId = crypto.randomUUID();
    const { serverSocket, response } = this.upgradeFactory();
    const attachment: SocketAttachment = {
      role: "client",
      peerId,
      allowHash: allow ?? undefined,
      pairedViaGate,
    };
    serverSocket.serializeAttachment(attachment);
    this.ctx.acceptWebSocket(serverSocket, ["client", `peer:${peerId}`]);

    this.safeSend(hostWs, { type: "peer_connected", peer_id: peerId });
    return response;
  }

  private async handlePushSubscribe(request: Request): Promise<Response> {
    let body: { clientAllowHash?: string; subscription?: WebPushSubscription };
    try {
      body = (await request.json()) as {
        clientAllowHash?: string;
        subscription?: WebPushSubscription;
      };
    } catch {
      return jsonResponse({ error: "Invalid JSON body" }, 400);
    }

    const allow = body.clientAllowHash?.toLowerCase() ?? null;
    if (!isHex64(allow)) {
      return jsonResponse({ error: "Invalid clientAllowHash" }, 400);
    }

    const allowed = (await this.ctx.storage.get<string[]>(STORAGE_ALLOWED_HASHES)) ?? [];
    if (!allowed.some((entry) => constantTimeEqualHex(entry.toLowerCase(), allow))) {
      return jsonResponse({ error: "Unknown client key" }, 403);
    }

    if (!body.subscription || !isValidPushEndpoint(body.subscription.endpoint)) {
      return jsonResponse({ error: "Invalid Web Push subscription" }, 400);
    }

    const subs =
      (await this.ctx.storage.get<Record<string, WebPushSubscription>>(STORAGE_PUSH_SUBS)) ?? {};
    subs[allow] = body.subscription;
    await this.ctx.storage.put(STORAGE_PUSH_SUBS, subs);
    return jsonResponse({ ok: true });
  }

  async webSocketMessage(ws: DurableSocketHandle, rawMessage: string | ArrayBuffer): Promise<void> {
    const attachment = ws.deserializeAttachment() as SocketAttachment | null;
    if (!attachment) {
      ws.close(1008, "Missing socket metadata");
      return;
    }

    const text =
      typeof rawMessage === "string"
        ? rawMessage
        : new TextDecoder().decode(new Uint8Array(rawMessage));

    if (utf8ByteLength(text) > MAX_RELAY_FRAME_BYTES) {
      if (attachment.role === "client") {
        ws.close(1009, "Frame exceeds 64 KiB limit");
      } else {
        this.safeSend(ws, {
          type: "relay_error",
          code: "FRAME_TOO_LARGE",
          message: "Frame exceeds 64 KiB limit",
        });
      }
      return;
    }

    let parsed: Record<string, unknown>;
    try {
      parsed = JSON.parse(text) as Record<string, unknown>;
    } catch {
      if (attachment.role === "client") {
        ws.close(1003, "Invalid JSON frame");
      }
      return;
    }

    if (attachment.role === "host") {
      await this.handleHostMessage(ws, parsed);
    } else if (attachment.role === "client" && attachment.peerId) {
      await this.handleClientMessage(ws, attachment.peerId, parsed);
    }
  }

  private async handleHostMessage(
    hostWs: DurableSocketHandle,
    frame: Record<string, unknown>,
  ): Promise<void> {
    switch (frame.type) {
      case "relay_policy": {
        const rawGate =
          typeof frame.pairing_gate_hash === "string"
            ? frame.pairing_gate_hash.toLowerCase()
            : "";
        const gateHash = isHex64(rawGate) ? rawGate : "";
        const openUntil =
          typeof frame.pairing_open_until === "number" && Number.isFinite(frame.pairing_open_until)
            ? frame.pairing_open_until
            : 0;
        const allowedRaw = Array.isArray(frame.allowed_client_hashes)
          ? frame.allowed_client_hashes
          : [];
        const allowed = allowedRaw
          .filter((item): item is string => isHex64(typeof item === "string" ? item : null))
          .map((item) => item.toLowerCase());

        await this.ctx.storage.put(STORAGE_PAIR_GATE_HASH, gateHash);
        await this.ctx.storage.put(STORAGE_PAIR_OPEN_UNTIL, openUntil);
        await this.ctx.storage.put(STORAGE_ALLOWED_HASHES, allowed);

        // Drop push subscriptions belonging to revoked clients.
        const subs =
          (await this.ctx.storage.get<Record<string, WebPushSubscription>>(STORAGE_PUSH_SUBS)) ??
          {};
        let subsChanged = false;
        for (const key of Object.keys(subs)) {
          if (!allowed.some((entry) => constantTimeEqualHex(entry, key))) {
            delete subs[key];
            subsChanged = true;
          }
        }
        if (subsChanged) {
          await this.ctx.storage.put(STORAGE_PUSH_SUBS, subs);
        }

        // Disconnect any non-pairing clients whose allowHash is no longer allowlisted.
        for (const clientWs of this.getSocketsByRole("client")) {
          const att = clientWs.deserializeAttachment() as SocketAttachment | null;
          if (
            att?.allowHash &&
            !att.pairedViaGate &&
            !allowed.some((entry) => constantTimeEqualHex(entry, att.allowHash!.toLowerCase()))
          ) {
            try {
              clientWs.close(4001, "Client access revoked");
            } catch {
              // Ignore closed socket.
            }
          }
        }
        break;
      }

      case "peer_frame": {
        const peerId = typeof frame.peer_id === "string" ? frame.peer_id : null;
        if (!peerId || !frame.frame || typeof frame.frame !== "object") {
          return;
        }
        const clientWs = this.findClientSocket(peerId);
        if (clientWs) {
          this.safeSend(clientWs, frame.frame);
        } else {
          this.safeSend(hostWs, { type: "peer_disconnected", peer_id: peerId });
        }
        break;
      }

      case "disconnect_peer": {
        const peerId = typeof frame.peer_id === "string" ? frame.peer_id : null;
        if (!peerId) {
          return;
        }
        const clientWs = this.findClientSocket(peerId);
        if (clientWs) {
          try {
            clientWs.close(4001, "Disconnected by host");
          } catch {
            // Ignore closed socket.
          }
        }
        break;
      }

      case "push_wakeup": {
        await this.dispatchPushWakeup();
        break;
      }

      default:
        break;
    }
  }

  private async handleClientMessage(
    clientWs: DurableSocketHandle,
    peerId: string,
    frame: Record<string, unknown>,
  ): Promise<void> {
    if (frame.type !== "hello" && frame.type !== "enc") {
      clientWs.close(1008, "Unexpected peer frame type");
      return;
    }
    const hostWs = this.findHostSocket();
    if (!hostWs) {
      this.safeSend(clientWs, {
        type: "relay_error",
        code: "HOST_OFFLINE",
        message: "Host Mac is offline",
      });
      clientWs.close(1013, "Host offline");
      return;
    }
    this.safeSend(hostWs, {
      type: "peer_frame",
      peer_id: peerId,
      frame,
    });
  }

  private async dispatchPushWakeup(): Promise<void> {
    const publicKey = this.env.VAPID_PUBLIC_KEY?.trim();
    const privateKey = this.env.VAPID_PRIVATE_KEY?.trim();
    if (!publicKey || !privateKey) {
      return;
    }

    const nowSec = this.nowSecFn();
    const lastPush = (await this.ctx.storage.get<number>(STORAGE_LAST_PUSH_AT)) ?? 0;
    if (nowSec - lastPush < PUSH_COOLDOWN_SEC) {
      return;
    }
    await this.ctx.storage.put(STORAGE_LAST_PUSH_AT, nowSec);

    const subs =
      (await this.ctx.storage.get<Record<string, WebPushSubscription>>(STORAGE_PUSH_SUBS)) ?? {};
    const entries = Object.entries(subs);
    if (entries.length === 0) {
      return;
    }

    const vapidConfig = {
      subject: this.env.VAPID_SUBJECT?.trim() || "mailto:admin@example.com",
      publicKeyB64Url: publicKey,
      privateKeyRawOrJwk: privateKey,
    };

    let mutated = false;
    for (const [allowHash, subscription] of entries) {
      const outcome = await sendPushTickle(subscription, vapidConfig).catch(() => "error");
      if (outcome === "gone") {
        delete subs[allowHash];
        mutated = true;
      }
    }
    if (mutated) {
      await this.ctx.storage.put(STORAGE_PUSH_SUBS, subs);
    }
  }

  async webSocketClose(ws: DurableSocketHandle): Promise<void> {
    const attachment = ws.deserializeAttachment() as SocketAttachment | null;
    if (!attachment) {
      return;
    }
    if (attachment.role === "client" && attachment.peerId) {
      const hostWs = this.findHostSocket();
      if (hostWs) {
        this.safeSend(hostWs, { type: "peer_disconnected", peer_id: attachment.peerId });
      }
    } else if (attachment.role === "host") {
      // Notify connected clients cleanly if no replacement host is attached.
      if (!this.findHostSocket()) {
        for (const clientWs of this.getSocketsByRole("client")) {
          try {
            clientWs.close(1001, "Host disconnected");
          } catch {
            // Ignore already-closed sockets.
          }
        }
      }
    }
  }

  async webSocketError(ws: DurableSocketHandle): Promise<void> {
    await this.webSocketClose(ws);
  }
}
