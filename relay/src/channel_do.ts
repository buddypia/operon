import { sanitizePushSubscription, sendPushTickle, type WebPushSubscription } from "./webpush.ts";

export interface Env {
  CHANNELS: DurableObjectNamespace;
  ASSETS?: Fetcher;
  RELAY_DEPLOY_TOKEN?: string;
  VAPID_PUBLIC_KEY?: string;
  VAPID_PRIVATE_KEY?: string;
  VAPID_SUBJECT?: string;
  SITE_AUTH_PASSWORD_HASH?: string;
  SITE_AUTH_SESSION_SECRET?: string;
  SITE_AUTH_LOCKED?: string;
  /** Local development only: serve without owner authentication when no SITE_AUTH_* secrets exist. */
  SITE_AUTH_ALLOW_OPEN?: string;
  SITE_AUTH_SESSION_TTL_SEC?: string;
}

export interface SocketAttachment {
  role: "host" | "client";
  peerId?: string;
  allowHash?: string;
  pairedViaGate?: boolean;
}

export const MAX_RELAY_FRAME_BYTES = 65_536;
export const MAX_CLIENTS_PER_CHANNEL = 8;
export const MAX_ALLOWED_CLIENTS = 64;
export const MAX_REVOKED_JTIS = 512;
/** `WebSocket.OPEN`. A socket that is closing is still listed by its object. */
const SOCKET_OPEN = 1;
const PUSH_COOLDOWN_SEC = 15;
const STORAGE_HOST_TOKEN_HASH = "host_token_hash";
const STORAGE_ALLOWED_HASHES = "allowed_client_hashes";
const STORAGE_PAIR_GATE_HASH = "pairing_gate_hash";
const STORAGE_PAIR_OPEN_UNTIL = "pairing_open_until";
const STORAGE_PUSH_SUBS = "push_subscriptions";
const STORAGE_LAST_PUSH_AT = "last_push_at";
const STORAGE_AUTH_RATE_STATE = "auth_rate_state";
const STORAGE_REVOKED_JTIS = "revoked_session_jtis";
const SESSION_JTI_RE = /^[A-Za-z0-9_-]{8,64}$/;
const MAX_REVOKED_JTI_TTL_SEC = 604_800;
const AUTH_RATE_WINDOW_SEC = 15 * 60;
const AUTH_RATE_LOCKOUT_SEC = 15 * 60;
const AUTH_IP_MAX_FAILS = 5;
const AUTH_GLOBAL_MAX_FAILS = 200;
const AUTH_GLOBAL_COOLDOWN_SEC = 60;

interface RateBucket {
  fails: number;
  windowStart: number;
  lockedUntil: number;
}

interface AuthRateState {
  global: RateBucket;
  byIp: Record<string, RateBucket>;
}

export async function sha256Hex(input: string): Promise<string> {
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
  readonly readyState: number;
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
    return this.ctx.getWebSockets(role).filter((ws) => ws.readyState === SOCKET_OPEN);
  }

  private closeClients(code: number, reason: string): void {
    for (const clientWs of this.getSocketsByRole("client")) {
      try {
        clientWs.close(code, reason);
      } catch {
        // Ignore already-closed sockets.
      }
    }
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
    if (request.method === "POST" && url.pathname.startsWith("/auth/rate-")) {
      return this.handleAuthRate(request, url.pathname);
    }
    if (request.method === "POST" && url.pathname.startsWith("/auth/session-")) {
      return this.handleAuthSession(request, url.pathname);
    }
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
    // A client's keys are between it and the connection the host had before.
    // Left open it would go on saying "connected" to a host that cannot read it.
    this.closeClients(1012, "Host reconnected");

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

    const sanitized = sanitizePushSubscription(body.subscription);
    if (!sanitized) {
      return jsonResponse({ error: "Invalid Web Push subscription" }, 400);
    }

    const subs =
      (await this.ctx.storage.get<Record<string, WebPushSubscription>>(STORAGE_PUSH_SUBS)) ?? {};
    for (const key of Object.keys(subs)) {
      if (!allowed.some((entry) => constantTimeEqualHex(entry.toLowerCase(), key.toLowerCase()))) {
        delete subs[key];
      }
    }
    if (!(allow in subs) && Object.keys(subs).length >= MAX_ALLOWED_CLIENTS) {
      return jsonResponse({ error: "Push subscription limit reached" }, 429);
    }
    subs[allow] = sanitized;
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
          .map((item) => item.toLowerCase())
          .slice(0, MAX_ALLOWED_CLIENTS);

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

        // Disconnect clients whose allowHash is no longer allowlisted, and close
        // lingering pairing sockets when both the allowlist and pairing gate are cleared.
        for (const clientWs of this.getSocketsByRole("client")) {
          const att = clientWs.deserializeAttachment() as SocketAttachment | null;
          const allowRevoked = Boolean(
            att?.allowHash &&
              !allowed.some((entry) => constantTimeEqualHex(entry, att.allowHash!.toLowerCase())),
          );
          const gateKillSwitch = Boolean(att?.pairedViaGate && allowed.length === 0 && !gateHash);
          if (allowRevoked || gateKillSwitch) {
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
    const outcomes = await Promise.allSettled(
      entries.map(async ([allowHash, subscription]) => {
        const outcome = await sendPushTickle(subscription, vapidConfig);
        return { allowHash, outcome };
      }),
    );
    for (const res of outcomes) {
      if (res.status === "fulfilled" && res.value.outcome === "gone") {
        delete subs[res.value.allowHash];
        mutated = true;
      }
    }
    if (mutated) {
      await this.ctx.storage.put(STORAGE_PUSH_SUBS, subs);
    }
  }

  private normalizeRateBucket(existing: RateBucket | undefined, nowSec: number): RateBucket {
    if (!existing) {
      return { fails: 0, windowStart: nowSec, lockedUntil: 0 };
    }
    if (existing.lockedUntil > nowSec) {
      return existing;
    }
    if (existing.lockedUntil > 0 && existing.lockedUntil <= nowSec) {
      return { fails: 0, windowStart: nowSec, lockedUntil: 0 };
    }
    if (nowSec - existing.windowStart >= AUTH_RATE_WINDOW_SEC) {
      return { fails: 0, windowStart: nowSec, lockedUntil: 0 };
    }
    return existing;
  }

  private revokedJtisCache: Record<string, number> | null = null;

  private async loadRevokedJtis(): Promise<Record<string, number>> {
    if (this.revokedJtisCache !== null) {
      return this.revokedJtisCache;
    }
    const stored =
      (await this.ctx.storage.get<Record<string, number>>(STORAGE_REVOKED_JTIS)) ?? {};
    this.revokedJtisCache = stored;
    return stored;
  }

  private async handleAuthSession(request: Request, pathname: string): Promise<Response> {
    let body: { jti?: unknown; expiresAt?: unknown };
    try {
      body = (await request.json()) as { jti?: unknown; expiresAt?: unknown };
    } catch {
      return jsonResponse({ error: "Invalid JSON body" }, 400);
    }
    const jti = typeof body.jti === "string" && SESSION_JTI_RE.test(body.jti) ? body.jti : null;
    if (!jti) {
      return jsonResponse({ error: "Invalid session id" }, 400);
    }
    const nowSec = this.nowSecFn();
    const existing = await this.loadRevokedJtis();

    if (pathname === "/auth/session-check") {
      const exp = existing[jti];
      return jsonResponse({ revoked: Boolean(typeof exp === "number" && exp > nowSec) });
    }

    if (pathname === "/auth/session-revoke") {
      const rawExp = body.expiresAt;
      if (typeof rawExp !== "number" || !Number.isFinite(rawExp)) {
        return jsonResponse({ error: "Invalid expiresAt" }, 400);
      }
      const pruned: Record<string, number> = {};
      for (const [k, exp] of Object.entries(existing)) {
        if (typeof exp === "number" && exp > nowSec) {
          pruned[k] = exp;
        }
      }
      const cappedExp = Math.min(Math.floor(rawExp), nowSec + MAX_REVOKED_JTI_TTL_SEC);
      if (cappedExp > nowSec) {
        pruned[jti] = cappedExp;
      }
      const entries = Object.entries(pruned);
      if (entries.length > MAX_REVOKED_JTIS) {
        entries.sort((a, b) => a[1] - b[1]);
        for (const [dropKey] of entries.slice(0, entries.length - MAX_REVOKED_JTIS)) {
          delete pruned[dropKey];
        }
      }
      this.revokedJtisCache = pruned;
      await this.ctx.storage.put(STORAGE_REVOKED_JTIS, pruned);
      return jsonResponse({ ok: true });
    }

    return jsonResponse({ error: "Not found" }, 404);
  }

  private async handleAuthRate(request: Request, pathname: string): Promise<Response> {
    let body: { ipHash?: unknown };
    try {
      body = (await request.json()) as { ipHash?: unknown };
    } catch {
      return jsonResponse({ error: "Invalid JSON body" }, 400);
    }
    const ipHash = typeof body.ipHash === "string" && isHex64(body.ipHash) ? body.ipHash.toLowerCase() : "unknown";
    const nowSec = this.nowSecFn();
    const state = (await this.ctx.storage.get<AuthRateState>(STORAGE_AUTH_RATE_STATE)) ?? {
      global: { fails: 0, windowStart: nowSec, lockedUntil: 0 },
      byIp: {},
    };

    const globalBucket = this.normalizeRateBucket(state.global, nowSec);
    const ipBucket = this.normalizeRateBucket(state.byIp[ipHash], nowSec);

    if (pathname === "/auth/rate-reset") {
      delete state.byIp[ipHash];
      state.global = globalBucket;
      await this.ctx.storage.put(STORAGE_AUTH_RATE_STATE, state);
      return jsonResponse({ ok: true, allowed: true, retryAfterSec: 0 });
    }

    const activeLockUntil = Math.max(globalBucket.lockedUntil, ipBucket.lockedUntil);
    if (pathname === "/auth/rate-check") {
      if (activeLockUntil > nowSec) {
        return jsonResponse({
          allowed: false,
          retryAfterSec: Math.max(1, activeLockUntil - nowSec),
        });
      }
      return jsonResponse({ allowed: true, retryAfterSec: 0 });
    }

    if (pathname === "/auth/rate-fail") {
      ipBucket.fails += 1;
      if (ipBucket.fails >= AUTH_IP_MAX_FAILS) {
        ipBucket.lockedUntil = nowSec + AUTH_RATE_LOCKOUT_SEC;
      }
      globalBucket.fails += 1;
      if (globalBucket.fails >= AUTH_GLOBAL_MAX_FAILS) {
        globalBucket.lockedUntil = nowSec + AUTH_GLOBAL_COOLDOWN_SEC;
      }

      // Prune stale IP buckets so Durable Object storage remains bounded.
      const prunedByIp: Record<string, RateBucket> = {};
      for (const [k, bucket] of Object.entries(state.byIp)) {
        const normalized = this.normalizeRateBucket(bucket, nowSec);
        if (normalized.fails > 0 || normalized.lockedUntil > nowSec) {
          prunedByIp[k] = normalized;
        }
      }
      prunedByIp[ipHash] = ipBucket;
      const keys = Object.keys(prunedByIp);
      if (keys.length > 128) {
        for (const extra of keys.slice(0, keys.length - 128)) {
          if (extra !== ipHash) {
            delete prunedByIp[extra];
          }
        }
      }

      await this.ctx.storage.put(STORAGE_AUTH_RATE_STATE, {
        global: globalBucket,
        byIp: prunedByIp,
      });

      const lockUntil = Math.max(globalBucket.lockedUntil, ipBucket.lockedUntil);
      if (lockUntil > nowSec) {
        return jsonResponse({
          allowed: false,
          retryAfterSec: Math.max(1, lockUntil - nowSec),
        });
      }
      return jsonResponse({ allowed: true, retryAfterSec: 0 });
    }

    return jsonResponse({ error: "Not found" }, 404);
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
        this.closeClients(1001, "Host disconnected");
      }
    }
  }

  async webSocketError(ws: DurableSocketHandle): Promise<void> {
    await this.webSocketClose(ws);
  }
}
