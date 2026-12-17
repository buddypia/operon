import { ChannelRelay, constantTimeEqualHex, type Env } from "./channel_do.ts";

export { ChannelRelay };

const CHANNEL_ID_RE = /^[0-9a-f]{64}$/i;

function securityHeaders(): HeadersInit {
  return {
    "X-Content-Type-Options": "nosniff",
    "X-Frame-Options": "DENY",
    "Referrer-Policy": "no-referrer",
    "Content-Security-Policy":
      "default-src 'self'; connect-src 'self' wss: ws:; img-src 'self' data:; style-src 'self'; script-src 'self'; base-uri 'none'; frame-ancestors 'none'; form-action 'none'",
  };
}

function withSecurityHeaders(response: Response): Response {
  if (response.status === 101) {
    return response;
  }
  const headers = new Headers(response.headers);
  const extra = securityHeaders() as Record<string, string>;
  for (const [k, v] of Object.entries(extra)) {
    headers.set(k, v);
  }
  return new Response(response.body, {
    status: response.status,
    statusText: response.statusText,
    headers,
  });
}

function jsonError(message: string, status: number): Response {
  return withSecurityHeaders(
    new Response(JSON.stringify({ error: message }), {
      status,
      headers: {
        "Content-Type": "application/json; charset=utf-8",
        "Cache-Control": "no-store",
      },
    }),
  );
}

function checkDeployToken(request: Request, env: Env): boolean {
  const configured = env.RELAY_DEPLOY_TOKEN?.trim();
  if (!configured) {
    return true;
  }
  const provided = request.headers.get("X-Operon-Relay-Token")?.trim();
  if (!provided) {
    return false;
  }
  return constantTimeEqualHex(configured, provided);
}

export default {
  async fetch(request: Request, env: Env): Promise<Response> {
    const url = new URL(request.url);

    if (url.pathname === "/api/health" && request.method === "GET") {
      return withSecurityHeaders(
        new Response(
          JSON.stringify({
            ok: true,
            service: "operon-relay",
            version: 1,
            pushConfigured: Boolean(env.VAPID_PUBLIC_KEY && env.VAPID_PRIVATE_KEY),
          }),
          {
            headers: {
              "Content-Type": "application/json; charset=utf-8",
              "Cache-Control": "no-store",
            },
          },
        ),
      );
    }

    if (url.pathname === "/api/push/vapid-public-key" && request.method === "GET") {
      return withSecurityHeaders(
        new Response(
          JSON.stringify({ publicKey: env.VAPID_PUBLIC_KEY?.trim() || null }),
          {
            headers: {
              "Content-Type": "application/json; charset=utf-8",
              "Cache-Control": "no-store",
            },
          },
        ),
      );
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
      return withSecurityHeaders(await stub.fetch(doReq));
    }

    const wsMatch = /^\/ws\/(host|client)\/([0-9a-f]{64})$/i.exec(url.pathname);
    if (wsMatch) {
      const role = wsMatch[1].toLowerCase();
      const channelId = wsMatch[2].toLowerCase();
      if (role === "host" && !checkDeployToken(request, env)) {
        return jsonError("Invalid relay deploy token", 403);
      }
      const stub = env.CHANNELS.get(env.CHANNELS.idFromName(channelId));
      const forwardUrl = new URL(request.url);
      forwardUrl.pathname = `/ws/${role}/${channelId}`;
      return stub.fetch(new Request(forwardUrl.toString(), request));
    }

    if (env.ASSETS) {
      return withSecurityHeaders(await env.ASSETS.fetch(request));
    }

    return jsonError("Not found", 404);
  },
};
