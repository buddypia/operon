import {
  AUTH_GATE_DO_NAME,
  MAX_LOGIN_BODY_BYTES,
  MAX_LOGIN_PASSWORD_LEN,
  checkSameOriginForBrowser,
  clientIpHash,
  createSessionToken,
  extractSessionToken,
  formatClearSessionCookie,
  formatSetSessionCookie,
  pageLanguage,
  renderLockedHtml,
  renderLoginHtml,
  resolveOwnerAuthState,
  verifyPasswordPbkdf2,
  verifySessionToken,
} from "./auth.ts";
import { ChannelRelay, constantTimeEqualHex, sha256Hex, type Env } from "./channel_do.ts";

export { ChannelRelay };

const CHANNEL_ID_RE = /^[0-9a-f]{64}$/i;
const MAX_PUSH_BODY_BYTES = 4_096;
// What the sign-in page needs before there is a session, and the icons a phone
// fetches without the page's cookie.
const PUBLIC_ASSETS = new Set([
  "/styles.css",
  "/login.js",
  "/i18n.js",
  "/icon-192.png",
  "/icon-512.png",
  "/apple-touch-icon.png",
]);
const STATIC_AUTH_BYPASS_ASSETS = new Set([
  "/styles.css",
  "/icon-192.png",
  "/icon-512.png",
  "/apple-touch-icon.png",
  "/manifest.webmanifest",
  "/sw.js",
]);
const JTI_CACHE_TTL_MS = 5_000;
const jtiRevokedCache = new Map<string, { revoked: boolean; expiresAtMs: number }>();

function securityHeaders(url?: URL): HeadersInit {
  const connectSrc = url
    ? `'self' ${url.protocol === "https:" ? "wss:" : "ws:"}//${url.host}`
    : "'self' wss:";
  return {
    "X-Content-Type-Options": "nosniff",
    "X-Frame-Options": "DENY",
    "Cross-Origin-Opener-Policy": "same-origin",
    "Cross-Origin-Resource-Policy": "same-origin",
    "Referrer-Policy": "no-referrer",
    "Permissions-Policy": "camera=(), microphone=(), geolocation=()",
    "Strict-Transport-Security": "max-age=31536000; includeSubDomains",
    "Content-Security-Policy": `default-src 'self'; connect-src ${connectSrc}; img-src 'self' data: blob:; media-src 'self' blob:; child-src 'self' blob:; frame-src 'self' blob:; style-src 'self'; script-src 'self'; object-src 'none'; base-uri 'none'; frame-ancestors 'none'; form-action 'none'`,
  };
}

function withSecurityHeaders(
  response: Response,
  options: { noStore?: boolean; url?: URL } = {},
): Response {
  if (response.status === 101) {
    return response;
  }
  const headers = new Headers(response.headers);
  const extra = securityHeaders(options.url) as Record<string, string>;
  for (const [k, v] of Object.entries(extra)) {
    headers.set(k, v);
  }
  if (options.noStore) {
    headers.set("Cache-Control", "no-store");
  }
  return new Response(response.body, {
    status: response.status,
    statusText: response.statusText,
    headers,
  });
}

function jsonResponse(
  body: unknown,
  status = 200,
  extraHeaders: Record<string, string> = {},
  url?: URL,
): Response {
  return withSecurityHeaders(
    new Response(JSON.stringify(body), {
      status,
      headers: {
        "Content-Type": "application/json; charset=utf-8",
        "Cache-Control": "no-store",
        ...extraHeaders,
      },
    }),
    { url },
  );
}

function jsonError(message: string, status: number, url?: URL): Response {
  return jsonResponse({ error: message }, status, {}, url);
}

function htmlResponse(html: string, status = 200, url?: URL): Response {
  return withSecurityHeaders(
    new Response(html, {
      status,
      headers: {
        "Content-Type": "text/html; charset=utf-8",
        "Cache-Control": "no-store",
      },
    }),
    { url },
  );
}

async function readTextWithLimit(request: Request, maxBytes: number): Promise<string | null> {
  const contentLength = request.headers.get("Content-Length");
  if (contentLength !== null) {
    const declared = Number.parseInt(contentLength, 10);
    if (Number.isFinite(declared) && declared > maxBytes) {
      return null;
    }
  }
  if (!request.body) {
    return "";
  }
  const reader = request.body.getReader();
  const chunks: Uint8Array[] = [];
  let total = 0;
  try {
    while (true) {
      const { done, value } = await reader.read();
      if (done) {
        break;
      }
      if (!value) {
        continue;
      }
      total += value.byteLength;
      if (total > maxBytes) {
        await reader.cancel();
        return null;
      }
      chunks.push(value);
    }
  } finally {
    reader.releaseLock();
  }
  const merged = new Uint8Array(total);
  let offset = 0;
  for (const chunk of chunks) {
    merged.set(chunk, offset);
    offset += chunk.byteLength;
  }
  return new TextDecoder().decode(merged);
}

async function checkDeployToken(request: Request, env: Env, required: boolean): Promise<boolean> {
  const configured = env.RELAY_DEPLOY_TOKEN?.trim() ?? "";
  if (!configured) {
    return !required;
  }
  const provided = request.headers.get("X-Operon-Relay-Token")?.trim() ?? "";
  if (!provided) {
    return false;
  }
  const [configuredHash, providedHash] = await Promise.all([
    sha256Hex(`operon-deploy-token-v1:${configured}`),
    sha256Hex(`operon-deploy-token-v1:${provided}`),
  ]);
  return constantTimeEqualHex(configuredHash, providedHash);
}

async function callAuthRateDo(
  env: Env,
  path: "/auth/rate-check" | "/auth/rate-fail" | "/auth/rate-reset",
  ipHash: string,
): Promise<{ allowed: boolean; retryAfterSec: number }> {
  const stub = env.CHANNELS.get(env.CHANNELS.idFromName(AUTH_GATE_DO_NAME));
  const res = await stub.fetch(
    new Request(`https://relay.internal${path}`, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ ipHash }),
    }),
  );
  const data = (await res.json()) as { allowed?: boolean; retryAfterSec?: number };
  return {
    allowed: data.allowed !== false,
    retryAfterSec: typeof data.retryAfterSec === "number" ? data.retryAfterSec : 0,
  };
}

async function revokeSessionJti(env: Env, jti: string, expiresAt: number): Promise<void> {
  jtiRevokedCache.set(jti, { revoked: true, expiresAtMs: Date.now() + JTI_CACHE_TTL_MS });
  const stub = env.CHANNELS.get(env.CHANNELS.idFromName(AUTH_GATE_DO_NAME));
  await stub.fetch(
    new Request("https://relay.internal/auth/session-revoke", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ jti, expiresAt }),
    }),
  );
}

async function isSessionJtiRevoked(env: Env, jti: string): Promise<boolean> {
  const now = Date.now();
  const cached = jtiRevokedCache.get(jti);
  if (cached && cached.expiresAtMs > now) {
    return cached.revoked;
  }
  const stub = env.CHANNELS.get(env.CHANNELS.idFromName(AUTH_GATE_DO_NAME));
  const res = await stub.fetch(
    new Request("https://relay.internal/auth/session-check", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ jti }),
    }),
  );
  const data = (await res.json()) as { revoked?: boolean };
  const revoked = data.revoked === true;
  if (jtiRevokedCache.size > 512) {
    for (const [k, v] of jtiRevokedCache) {
      if (v.expiresAtMs <= now) jtiRevokedCache.delete(k);
    }
    if (jtiRevokedCache.size > 512) {
      jtiRevokedCache.clear();
    }
  }
  jtiRevokedCache.set(jti, { revoked, expiresAtMs: now + JTI_CACHE_TTL_MS });
  return revoked;
}

async function isRequestAuthenticated(
  request: Request,
  url: URL,
  env: Env,
  sessionSecret: string,
  skipRevocationCheck = false,
): Promise<boolean> {
  const token = extractSessionToken(request, url);
  if (!token) {
    return false;
  }
  const check = await verifySessionToken(token, sessionSecret);
  if (!check.valid || !check.jti) {
    return false;
  }
  if (skipRevocationCheck) {
    return true;
  }
  return !(await isSessionJtiRevoked(env, check.jti));
}

export default {
  async fetch(request: Request, env: Env): Promise<Response> {
    const url = new URL(request.url);
    const authState = resolveOwnerAuthState(env);

    // Fail-closed lock / misconfiguration state blocks every operational route.
    if (authState.mode === "locked" || authState.mode === "misconfigured") {
      if (url.pathname === "/api/auth/status" && request.method === "GET") {
        return jsonResponse(
          {
            authRequired: true,
            authenticated: false,
            locked: authState.mode === "locked",
            misconfigured: authState.mode === "misconfigured",
          },
          200,
          {},
          url,
        );
      }
      if (url.pathname === "/styles.css" && request.method === "GET" && env.ASSETS) {
        return withSecurityHeaders(await env.ASSETS.fetch(request), { url });
      }
      if ((url.pathname === "/" || url.pathname === "/login") && request.method === "GET") {
        return htmlResponse(
          renderLockedHtml(
            authState.mode === "misconfigured" ? authState.reason : undefined,
            pageLanguage(request),
          ),
          503,
          url,
        );
      }
      if (url.pathname.startsWith("/ws/host/")) {
        return jsonError("Relay owner lock active", 403, url);
      }
      return jsonError("Owner authentication locked or misconfigured", 503, url);
    }

    // Auth status / login / logout endpoints.
    if (url.pathname === "/api/auth/status" && request.method === "GET") {
      if (authState.mode === "open") {
        return jsonResponse({ authRequired: false, authenticated: true }, 200, {}, url);
      }
      const skipRevocation =
        request.method === "GET" && STATIC_AUTH_BYPASS_ASSETS.has(url.pathname);
      const authenticated = await isRequestAuthenticated(
        request,
        url,
        env,
        authState.sessionSecret,
        skipRevocation,
      );
      return jsonResponse({ authRequired: true, authenticated }, 200, {}, url);
    }

    if (url.pathname === "/api/auth/login" && request.method === "POST") {
      if (authState.mode === "open") {
        return jsonResponse({ ok: true, authRequired: false }, 200, {}, url);
      }
      if (!checkSameOriginForBrowser(request, url)) {
        return jsonError("Cross-origin request rejected", 403, url);
      }
      const contentType = request.headers.get("Content-Type")?.toLowerCase() ?? "";
      if (!contentType.includes("application/json")) {
        return jsonError("Expected application/json", 415, url);
      }
      const rawBody = await readTextWithLimit(request, MAX_LOGIN_BODY_BYTES);
      if (rawBody === null) {
        return jsonError("Request body too large", 413, url);
      }
      let payload: { password?: unknown };
      try {
        payload = JSON.parse(rawBody) as { password?: unknown };
      } catch {
        return jsonError("Invalid JSON body", 400, url);
      }
      if (
        typeof payload.password !== "string" ||
        payload.password.length === 0 ||
        payload.password.length > MAX_LOGIN_PASSWORD_LEN
      ) {
        return jsonError("Invalid password length", 400, url);
      }

      const ipHash = await clientIpHash(request);
      const rateCheck = await callAuthRateDo(env, "/auth/rate-check", ipHash);
      if (!rateCheck.allowed) {
        return jsonResponse(
          { error: "Too many failed login attempts", retryAfterSec: rateCheck.retryAfterSec },
          429,
          { "Retry-After": String(rateCheck.retryAfterSec) },
          url,
        );
      }

      const passwordValid = await verifyPasswordPbkdf2(payload.password, authState.passwordHash);
      if (!passwordValid) {
        const failOutcome = await callAuthRateDo(env, "/auth/rate-fail", ipHash);
        if (!failOutcome.allowed) {
          return jsonResponse(
            { error: "Too many failed login attempts", retryAfterSec: failOutcome.retryAfterSec },
            429,
            { "Retry-After": String(failOutcome.retryAfterSec) },
            url,
          );
        }
        return jsonError("Invalid owner password", 401, url);
      }

      await callAuthRateDo(env, "/auth/rate-reset", ipHash);
      const { token, expiresAt } = await createSessionToken(authState.sessionSecret, authState.ttlSec);
      const isNativeClient = request.headers.get("X-Operon-Client")?.trim().toLowerCase() === "native";
      const responseBody = isNativeClient
        ? { ok: true, expiresAt, sessionToken: token }
        : { ok: true, expiresAt };

      return jsonResponse(
        responseBody,
        200,
        {
          "Set-Cookie": formatSetSessionCookie(token, authState.ttlSec, url),
        },
        url,
      );
    }

    if (url.pathname === "/api/auth/logout" && request.method === "POST") {
      if (!checkSameOriginForBrowser(request, url)) {
        return jsonError("Cross-origin request rejected", 403, url);
      }
      if (authState.mode === "enabled") {
        const token = extractSessionToken(request, url);
        if (token) {
          const check = await verifySessionToken(token, authState.sessionSecret);
          if (check.valid && check.jti && typeof check.expiresAt === "number") {
            await revokeSessionJti(env, check.jti, check.expiresAt);
          }
        }
      }
      return jsonResponse(
        { ok: true },
        200,
        {
          "Set-Cookie": formatClearSessionCookie(url),
        },
        url,
      );
    }

    // Mac host WebSocket authenticates with X-Operon-Relay-Token + channel host bearer token.
    const wsMatch = /^\/ws\/(host|client)\/([0-9a-f]{64})$/i.exec(url.pathname);
    if (wsMatch && wsMatch[1].toLowerCase() === "host") {
      const channelId = wsMatch[2].toLowerCase();
      if (!(await checkDeployToken(request, env, authState.mode === "enabled"))) {
        return jsonError("Invalid or missing relay deploy token", 403, url);
      }
      const stub = env.CHANNELS.get(env.CHANNELS.idFromName(channelId));
      const forwardUrl = new URL(request.url);
      forwardUrl.pathname = `/ws/host/${channelId}`;
      return stub.fetch(new Request(forwardUrl.toString(), request));
    }

    // Enforce owner authentication across all UI, asset, API, and client WebSocket routes when enabled.
    if (authState.mode === "enabled") {
      if (PUBLIC_ASSETS.has(url.pathname) && request.method === "GET") {
        if (env.ASSETS) {
          return withSecurityHeaders(await env.ASSETS.fetch(request), { url });
        }
        return jsonError("Static asset unavailable", 404, url);
      }

      const skipRevocation =
        request.method === "GET" && STATIC_AUTH_BYPASS_ASSETS.has(url.pathname);
      const authenticated = await isRequestAuthenticated(
        request,
        url,
        env,
        authState.sessionSecret,
        skipRevocation,
      );
      if (!authenticated) {
        if ((url.pathname === "/" || url.pathname === "/login") && request.method === "GET") {
          return htmlResponse(renderLoginHtml(pageLanguage(request)), 200, url);
        }
        return jsonError("Authentication required", 401, url);
      }

      if (url.pathname === "/login" && request.method === "GET") {
        return withSecurityHeaders(Response.redirect(new URL("/", url).toString(), 302), {
          noStore: true,
          url,
        });
      }
    }

    if (url.pathname === "/api/health" && request.method === "GET") {
      return jsonResponse(
        {
          ok: true,
          service: "operon-relay",
          version: 1,
          authRequired: authState.mode !== "open",
          pushConfigured: Boolean(env.VAPID_PUBLIC_KEY && env.VAPID_PRIVATE_KEY),
        },
        200,
        {},
        url,
      );
    }

    if (url.pathname === "/api/push/vapid-public-key" && request.method === "GET") {
      return jsonResponse({ publicKey: env.VAPID_PUBLIC_KEY?.trim() || null }, 200, {}, url);
    }

    if (url.pathname === "/api/push/subscribe" && request.method === "POST") {
      if (!checkSameOriginForBrowser(request, url)) {
        return jsonError("Cross-origin request rejected", 403, url);
      }
      const contentType = request.headers.get("Content-Type")?.toLowerCase() ?? "";
      if (!contentType.includes("application/json")) {
        return jsonError("Expected application/json", 415, url);
      }
      const rawBody = await readTextWithLimit(request, MAX_PUSH_BODY_BYTES);
      if (rawBody === null) {
        return jsonError("Request body too large", 413, url);
      }
      let cloned: { channelId?: string; clientAllowHash?: string; subscription?: unknown };
      try {
        cloned = JSON.parse(rawBody) as {
          channelId?: string;
          clientAllowHash?: string;
          subscription?: unknown;
        };
      } catch {
        return jsonError("Invalid JSON body", 400, url);
      }

      const channelId = cloned.channelId?.toLowerCase() ?? "";
      if (!CHANNEL_ID_RE.test(channelId)) {
        return jsonError("Invalid channelId", 400, url);
      }
      const stub = env.CHANNELS.get(env.CHANNELS.idFromName(channelId));
      const doReq = new Request("https://relay.internal/push/subscribe", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({
          clientAllowHash: cloned.clientAllowHash,
          subscription: cloned.subscription,
        }),
      });
      return withSecurityHeaders(await stub.fetch(doReq), { noStore: true, url });
    }

    if (wsMatch) {
      if (!checkSameOriginForBrowser(request, url)) {
        return jsonError("Cross-origin WebSocket rejected", 403, url);
      }
      const channelId = wsMatch[2].toLowerCase();
      const stub = env.CHANNELS.get(env.CHANNELS.idFromName(channelId));
      const forwardUrl = new URL(request.url);
      forwardUrl.pathname = `/ws/client/${channelId}`;
      return stub.fetch(new Request(forwardUrl.toString(), request));
    }

    if (env.ASSETS) {
      return withSecurityHeaders(await env.ASSETS.fetch(request), {
        noStore: authState.mode !== "open",
        url,
      });
    }

    return jsonError("Not found", 404, url);
  },
};
