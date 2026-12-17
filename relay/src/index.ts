import {
  AUTH_GATE_DO_NAME,
  checkSameOriginForBrowser,
  clientIpHash,
  createSessionToken,
  extractSessionToken,
  formatClearSessionCookie,
  formatSetSessionCookie,
  renderLockedHtml,
  renderLoginHtml,
  resolveOwnerAuthState,
  verifyPasswordPbkdf2,
  verifySessionToken,
} from "./auth.ts";
import { ChannelRelay, constantTimeEqualHex, type Env } from "./channel_do.ts";

export { ChannelRelay };

const CHANNEL_ID_RE = /^[0-9a-f]{64}$/i;

function securityHeaders(): HeadersInit {
  return {
    "X-Content-Type-Options": "nosniff",
    "X-Frame-Options": "DENY",
    "Referrer-Policy": "no-referrer",
    "Permissions-Policy": "camera=(), microphone=(), geolocation=()",
    "Strict-Transport-Security": "max-age=31536000; includeSubDomains",
    "Content-Security-Policy":
      "default-src 'self'; connect-src 'self' wss: ws:; img-src 'self' data:; style-src 'self'; script-src 'self'; base-uri 'none'; frame-ancestors 'none'; form-action 'none'",
  };
}

function withSecurityHeaders(response: Response, options: { noStore?: boolean } = {}): Response {
  if (response.status === 101) {
    return response;
  }
  const headers = new Headers(response.headers);
  const extra = securityHeaders() as Record<string, string>;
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
  );
}

function jsonError(message: string, status: number): Response {
  return jsonResponse({ error: message }, status);
}

function htmlResponse(html: string, status = 200): Response {
  return withSecurityHeaders(
    new Response(html, {
      status,
      headers: {
        "Content-Type": "text/html; charset=utf-8",
        "Cache-Control": "no-store",
      },
    }),
  );
}

function checkDeployToken(request: Request, env: Env, required: boolean): boolean {
  const configured = env.RELAY_DEPLOY_TOKEN?.trim() ?? "";
  if (!configured) {
    return !required;
  }
  const provided = request.headers.get("X-Operon-Relay-Token")?.trim() ?? "";
  if (!provided) {
    return false;
  }
  return constantTimeEqualHex(configured, provided);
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

async function isRequestAuthenticated(
  request: Request,
  url: URL,
  sessionSecret: string,
): Promise<boolean> {
  const token = extractSessionToken(request, url);
  if (!token) {
    return false;
  }
  const check = await verifySessionToken(token, sessionSecret);
  return check.valid;
}

export default {
  async fetch(request: Request, env: Env): Promise<Response> {
    const url = new URL(request.url);
    const authState = resolveOwnerAuthState(env);

    // Fail-closed lock / misconfiguration state blocks every operational route.
    if (authState.mode === "locked" || authState.mode === "misconfigured") {
      if (url.pathname === "/api/auth/status" && request.method === "GET") {
        return jsonResponse({
          authRequired: true,
          authenticated: false,
          locked: authState.mode === "locked",
          misconfigured: authState.mode === "misconfigured",
        });
      }
      if (url.pathname === "/styles.css" && request.method === "GET" && env.ASSETS) {
        return withSecurityHeaders(await env.ASSETS.fetch(request));
      }
      if ((url.pathname === "/" || url.pathname === "/login") && request.method === "GET") {
        return htmlResponse(
          renderLockedHtml(authState.mode === "misconfigured" ? authState.reason : undefined),
          503,
        );
      }
      if (url.pathname.startsWith("/ws/host/")) {
        return jsonError("Relay owner lock active", 403);
      }
      return jsonError("Owner authentication locked or misconfigured", 503);
    }

    // Auth status / login / logout endpoints.
    if (url.pathname === "/api/auth/status" && request.method === "GET") {
      if (authState.mode === "open") {
        return jsonResponse({ authRequired: false, authenticated: true });
      }
      const authenticated = await isRequestAuthenticated(request, url, authState.sessionSecret);
      return jsonResponse({ authRequired: true, authenticated });
    }

    if (url.pathname === "/api/auth/login" && request.method === "POST") {
      if (authState.mode === "open") {
        return jsonResponse({ ok: true, authRequired: false });
      }
      if (!checkSameOriginForBrowser(request, url)) {
        return jsonError("Cross-origin request rejected", 403);
      }
      const contentType = request.headers.get("Content-Type")?.toLowerCase() ?? "";
      if (!contentType.includes("application/json")) {
        return jsonError("Expected application/json", 415);
      }
      let payload: { password?: unknown };
      try {
        payload = (await request.json()) as { password?: unknown };
      } catch {
        return jsonError("Invalid JSON body", 400);
      }
      if (typeof payload.password !== "string" || payload.password.length === 0) {
        return jsonError("Password is required", 400);
      }

      const ipHash = await clientIpHash(request);
      const rateCheck = await callAuthRateDo(env, "/auth/rate-check", ipHash);
      if (!rateCheck.allowed) {
        return jsonResponse(
          { error: "Too many failed login attempts", retryAfterSec: rateCheck.retryAfterSec },
          429,
          { "Retry-After": String(rateCheck.retryAfterSec) },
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
          );
        }
        return jsonError("Invalid owner password", 401);
      }

      await callAuthRateDo(env, "/auth/rate-reset", ipHash);
      const { token, expiresAt } = await createSessionToken(authState.sessionSecret, authState.ttlSec);
      const isNativeClient = request.headers.get("X-Operon-Client")?.trim().toLowerCase() === "native";
      const responseBody = isNativeClient
        ? { ok: true, expiresAt, sessionToken: token }
        : { ok: true, expiresAt };

      return jsonResponse(responseBody, 200, {
        "Set-Cookie": formatSetSessionCookie(token, authState.ttlSec, url),
      });
    }

    if (url.pathname === "/api/auth/logout" && request.method === "POST") {
      if (!checkSameOriginForBrowser(request, url)) {
        return jsonError("Cross-origin request rejected", 403);
      }
      return jsonResponse({ ok: true }, 200, {
        "Set-Cookie": formatClearSessionCookie(url),
      });
    }

    // Mac host WebSocket authenticates with X-Operon-Relay-Token + channel host bearer token.
    const wsMatch = /^\/ws\/(host|client)\/([0-9a-f]{64})$/i.exec(url.pathname);
    if (wsMatch && wsMatch[1].toLowerCase() === "host") {
      const channelId = wsMatch[2].toLowerCase();
      if (!checkDeployToken(request, env, authState.mode === "enabled")) {
        return jsonError("Invalid or missing relay deploy token", 403);
      }
      const stub = env.CHANNELS.get(env.CHANNELS.idFromName(channelId));
      const forwardUrl = new URL(request.url);
      forwardUrl.pathname = `/ws/host/${channelId}`;
      return stub.fetch(new Request(forwardUrl.toString(), request));
    }

    // Enforce owner authentication across all UI, asset, API, and client WebSocket routes when enabled.
    if (authState.mode === "enabled") {
      if ((url.pathname === "/styles.css" || url.pathname === "/login.js") && request.method === "GET") {
        if (env.ASSETS) {
          return withSecurityHeaders(await env.ASSETS.fetch(request));
        }
        return jsonError("Static asset unavailable", 404);
      }

      const authenticated = await isRequestAuthenticated(request, url, authState.sessionSecret);
      if (!authenticated) {
        if ((url.pathname === "/" || url.pathname === "/login") && request.method === "GET") {
          return htmlResponse(renderLoginHtml(), 200);
        }
        return jsonError("Authentication required", 401);
      }

      if (url.pathname === "/login" && request.method === "GET") {
        return Response.redirect(new URL("/", url).toString(), 302);
      }
    }

    if (url.pathname === "/api/health" && request.method === "GET") {
      return jsonResponse({
        ok: true,
        service: "operon-relay",
        version: 1,
        authRequired: authState.mode !== "open",
        pushConfigured: Boolean(env.VAPID_PUBLIC_KEY && env.VAPID_PRIVATE_KEY),
      });
    }

    if (url.pathname === "/api/push/vapid-public-key" && request.method === "GET") {
      return jsonResponse({ publicKey: env.VAPID_PUBLIC_KEY?.trim() || null });
    }

    if (url.pathname === "/api/push/subscribe" && request.method === "POST") {
      let cloned: { channelId?: string; clientAllowHash?: string; subscription?: unknown };
      try {
        cloned = (await request.clone().json()) as {
          channelId?: string;
          clientAllowHash?: string;
          subscription?: unknown;
        };
      } catch {
        return jsonError("Invalid JSON body", 400);
      }

      const channelId = cloned.channelId?.toLowerCase() ?? "";
      if (!CHANNEL_ID_RE.test(channelId)) {
        return jsonError("Invalid channelId", 400);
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
      return withSecurityHeaders(await stub.fetch(doReq), { noStore: true });
    }

    if (wsMatch) {
      const channelId = wsMatch[2].toLowerCase();
      const stub = env.CHANNELS.get(env.CHANNELS.idFromName(channelId));
      const forwardUrl = new URL(request.url);
      forwardUrl.pathname = `/ws/client/${channelId}`;
      return stub.fetch(new Request(forwardUrl.toString(), request));
    }

    if (env.ASSETS) {
      return withSecurityHeaders(await env.ASSETS.fetch(request), {
        noStore: authState.mode !== "open",
      });
    }

    return jsonError("Not found", 404);
  },
};
