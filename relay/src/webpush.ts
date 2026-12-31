export interface WebPushSubscription {
  endpoint: string;
  expirationTime?: number | null;
  keys?: {
    p256dh?: string;
    auth?: string;
  };
}

export interface VapidConfig {
  subject: string;
  publicKeyB64Url: string;
  privateKeyRawOrJwk: string;
}

function bytesToBase64Url(bytes: Uint8Array): string {
  let binary = "";
  for (let i = 0; i < bytes.length; i += 1) {
    binary += String.fromCharCode(bytes[i]);
  }
  return btoa(binary).replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/g, "");
}

function base64UrlToBytes(raw: string): Uint8Array {
  const padded = raw.replace(/-/g, "+").replace(/_/g, "/") + "===".slice((raw.length + 3) % 4);
  const binary = atob(padded);
  const out = new Uint8Array(binary.length);
  for (let i = 0; i < binary.length; i += 1) {
    out[i] = binary.charCodeAt(i);
  }
  return out;
}

function utf8ToBase64Url(text: string): string {
  return bytesToBase64Url(new TextEncoder().encode(text));
}

const vapidKeyCache = new Map<string, CryptoKey>();

async function importVapidSigningKey(
  publicKeyB64Url: string,
  privateKeyRawOrJwk: string,
): Promise<CryptoKey> {
  const trimmed = privateKeyRawOrJwk.trim();
  const cacheKey = `${publicKeyB64Url.trim()}\0${trimmed}`;
  const cached = vapidKeyCache.get(cacheKey);
  if (cached) {
    return cached;
  }
  let key: CryptoKey;
  if (trimmed.startsWith("{")) {
    const jwk = JSON.parse(trimmed) as JsonWebKey;
    key = await crypto.subtle.importKey(
      "jwk",
      { ...jwk, kty: "EC", crv: "P-256", key_ops: ["sign"] },
      { name: "ECDSA", namedCurve: "P-256" },
      false,
      ["sign"],
    );
  } else {
    const privBytes = base64UrlToBytes(trimmed);
    if (privBytes.length === 32) {
      const pubBytes = base64UrlToBytes(publicKeyB64Url.trim());
      if (pubBytes.length !== 65 || pubBytes[0] !== 0x04) {
        throw new Error("VAPID_PUBLIC_KEY must be an uncompressed 65-byte P-256 point");
      }
      const jwk: JsonWebKey = {
        kty: "EC",
        crv: "P-256",
        x: bytesToBase64Url(pubBytes.slice(1, 33)),
        y: bytesToBase64Url(pubBytes.slice(33, 65)),
        d: bytesToBase64Url(privBytes),
        ext: false,
        key_ops: ["sign"],
      };
      key = await crypto.subtle.importKey(
        "jwk",
        jwk,
        { name: "ECDSA", namedCurve: "P-256" },
        false,
        ["sign"],
      );
      privBytes.fill(0);
    } else {
      key = await crypto.subtle.importKey(
        "pkcs8",
        new Uint8Array(privBytes),
        { name: "ECDSA", namedCurve: "P-256" },
        false,
        ["sign"],
      );
      privBytes.fill(0);
    }
  }
  if (vapidKeyCache.size >= 8) {
    vapidKeyCache.clear();
  }
  vapidKeyCache.set(cacheKey, key);
  return key;
}

export async function createVapidJwt(
  audience: string,
  config: VapidConfig,
  nowSec = Math.floor(Date.now() / 1000),
): Promise<string> {
  const headerB64 = utf8ToBase64Url(JSON.stringify({ typ: "JWT", alg: "ES256" }));
  const payloadB64 = utf8ToBase64Url(
    JSON.stringify({
      aud: audience,
      exp: nowSec + 12 * 3600,
      sub: config.subject,
    }),
  );
  const signingInput = `${headerB64}.${payloadB64}`;
  const key = await importVapidSigningKey(
    config.publicKeyB64Url,
    config.privateKeyRawOrJwk,
  );
  const sigBuffer = await crypto.subtle.sign(
    { name: "ECDSA", hash: "SHA-256" },
    key,
    new TextEncoder().encode(signingInput),
  );
  const sigB64 = bytesToBase64Url(new Uint8Array(sigBuffer));
  return `${signingInput}.${sigB64}`;
}

export const MAX_PUSH_ENDPOINT_LEN = 2048;
export const MAX_PUSH_KEY_LEN = 256;
const PUSH_REQUEST_TIMEOUT_MS = 10_000;
const ALLOWED_PUSH_DOMAINS = [
  "push.apple.com",
  "push.services.mozilla.com",
  "fcm.googleapis.com",
  "android.googleapis.com",
  "notify.windows.com",
  "push.opera.com",
  "push.samsungosp.com",
];
const PUSH_KEY_RE = /^[A-Za-z0-9+/_-]{1,256}={0,2}$/;
const IPV4_LITERAL_RE = /^(\d{1,3}\.){3}\d{1,3}$/;
const NUMERIC_HOST_RE = /^(\d+|0x[0-9a-f]+)$/i;
const CONTROL_OR_SPACE_RE = /[\s\x00-\x1f\x7f]/;

export function isValidPushEndpoint(endpoint: string): boolean {
  if (
    typeof endpoint !== "string" ||
    endpoint.length === 0 ||
    endpoint.length > MAX_PUSH_ENDPOINT_LEN ||
    CONTROL_OR_SPACE_RE.test(endpoint)
  ) {
    return false;
  }
  try {
    const parsed = new URL(endpoint);
    if (parsed.protocol !== "https:") {
      return false;
    }
    if (parsed.username !== "" || parsed.password !== "") {
      return false;
    }
    if (parsed.port !== "" && parsed.port !== "443") {
      return false;
    }
    const host = parsed.hostname.toLowerCase();
    if (
      !host ||
      host.endsWith(".") ||
      host.startsWith("[") ||
      host.includes(":") ||
      IPV4_LITERAL_RE.test(host) ||
      NUMERIC_HOST_RE.test(host) ||
      host === "localhost" ||
      host.endsWith(".local") ||
      host.endsWith(".internal")
    ) {
      return false;
    }
    return ALLOWED_PUSH_DOMAINS.some(
      (domain) => host === domain || host.endsWith(`.${domain}`),
    );
  } catch {
    return false;
  }
}

export function sanitizePushSubscription(raw: unknown): WebPushSubscription | null {
  if (!raw || typeof raw !== "object" || Array.isArray(raw)) {
    return null;
  }
  const obj = raw as Record<string, unknown>;
  if (typeof obj.endpoint !== "string" || !isValidPushEndpoint(obj.endpoint)) {
    return null;
  }
  const out: WebPushSubscription = { endpoint: obj.endpoint };
  if (obj.expirationTime !== undefined) {
    if (
      obj.expirationTime !== null &&
      (typeof obj.expirationTime !== "number" || !Number.isFinite(obj.expirationTime))
    ) {
      return null;
    }
    out.expirationTime = obj.expirationTime;
  }
  if (obj.keys !== undefined && obj.keys !== null) {
    if (typeof obj.keys !== "object" || Array.isArray(obj.keys)) {
      return null;
    }
    const rawKeys = obj.keys as Record<string, unknown>;
    const cleanKeys: { p256dh?: string; auth?: string } = {};
    for (const keyName of ["p256dh", "auth"] as const) {
      const value = rawKeys[keyName];
      if (value === undefined) {
        continue;
      }
      if (typeof value !== "string" || value.length > MAX_PUSH_KEY_LEN || !PUSH_KEY_RE.test(value)) {
        return null;
      }
      cleanKeys[keyName] = value;
    }
    if (Object.keys(cleanKeys).length > 0) {
      out.keys = cleanKeys;
    }
  }
  return out;
}

/**
 * Sends a zero-payload Web Push wakeup tickle so no prompt/session content
 * ever traverses push infrastructure.
 */
export async function sendPushTickle(
  subscription: WebPushSubscription,
  config: VapidConfig,
  fetchFn: typeof fetch = fetch,
): Promise<"ok" | "gone" | "error"> {
  if (!isValidPushEndpoint(subscription.endpoint)) {
    return "gone";
  }
  const url = new URL(subscription.endpoint);
  const jwt = await createVapidJwt(url.origin, config);
  const response = await fetchFn(subscription.endpoint, {
    method: "POST",
    redirect: "error",
    signal: AbortSignal.timeout(PUSH_REQUEST_TIMEOUT_MS),
    headers: {
      Authorization: `vapid t=${jwt}, k=${config.publicKeyB64Url}`,
      TTL: "120",
      Urgency: "high",
      "Content-Length": "0",
    },
  });
  if (response.status >= 200 && response.status < 300) {
    return "ok";
  }
  if (response.status === 404 || response.status === 410) {
    return "gone";
  }
  return "error";
}
