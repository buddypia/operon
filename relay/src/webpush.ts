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

async function importVapidSigningKey(
  publicKeyB64Url: string,
  privateKeyRawOrJwk: string,
): Promise<CryptoKey> {
  const trimmed = privateKeyRawOrJwk.trim();
  if (trimmed.startsWith("{")) {
    const jwk = JSON.parse(trimmed) as JsonWebKey;
    return crypto.subtle.importKey(
      "jwk",
      { ...jwk, kty: "EC", crv: "P-256", key_ops: ["sign"] },
      { name: "ECDSA", namedCurve: "P-256" },
      false,
      ["sign"],
    );
  }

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
    return crypto.subtle.importKey(
      "jwk",
      jwk,
      { name: "ECDSA", namedCurve: "P-256" },
      false,
      ["sign"],
    );
  }

  return crypto.subtle.importKey(
    "pkcs8",
    new Uint8Array(privBytes),
    { name: "ECDSA", namedCurve: "P-256" },
    false,
    ["sign"],
  );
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

export function isValidPushEndpoint(endpoint: string): boolean {
  try {
    const parsed = new URL(endpoint);
    return parsed.protocol === "https:" && endpoint.length <= 2048;
  } catch {
    return false;
  }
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
