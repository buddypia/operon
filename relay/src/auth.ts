import type { Env } from "./channel_do.ts";

export const AUTH_GATE_DO_NAME = "__auth_gate__";
export const MIN_PBKDF2_ITERATIONS = 100_000;
// Cloudflare Workers WebCrypto enforces a 100,000-iteration PBKDF2 ceiling.
export const MAX_PBKDF2_ITERATIONS = 100_000;
export const MAX_LOGIN_PASSWORD_LEN = 1024;
export const MAX_LOGIN_BODY_BYTES = 4_096;
export const DEFAULT_SESSION_TTL_SEC = 86_400;
export const MIN_SESSION_TTL_SEC = 300;
export const MAX_SESSION_TTL_SEC = 604_800;
const SESSION_JTI_RE = /^[A-Za-z0-9_-]{8,64}$/;

export type OwnerAuthState =
  | { mode: "open" }
  | { mode: "locked" }
  | { mode: "misconfigured"; reason: string }
  | {
      mode: "enabled";
      passwordHash: string;
      sessionSecret: string;
      ttlSec: number;
    };

function toBase64Url(bytes: Uint8Array): string {
  let binary = "";
  for (let i = 0; i < bytes.length; i += 1) {
    binary += String.fromCharCode(bytes[i]);
  }
  return btoa(binary).replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/g, "");
}

function fromBase64Url(value: string): Uint8Array | null {
  if (!/^[A-Za-z0-9_-]+$/.test(value)) {
    return null;
  }
  const padded = value.replace(/-/g, "+").replace(/_/g, "/") + "=".repeat((4 - (value.length % 4)) % 4);
  try {
    const binary = atob(padded);
    const out = new Uint8Array(binary.length);
    for (let i = 0; i < binary.length; i += 1) {
      out[i] = binary.charCodeAt(i);
    }
    return out;
  } catch {
    return null;
  }
}

export function constantTimeEqualBytes(a: Uint8Array, b: Uint8Array): boolean {
  if (a.length !== b.length) {
    return false;
  }
  let diff = 0;
  for (let i = 0; i < a.length; i += 1) {
    diff |= a[i] ^ b[i];
  }
  return diff === 0;
}

interface ParsedPbkdf2Hash {
  iterations: number;
  salt: Uint8Array;
  derivedKey: Uint8Array;
}

function parsePbkdf2Hash(encoded: string): ParsedPbkdf2Hash | null {
  const parts = encoded.split("$");
  if (parts.length !== 4 || parts[0] !== "pbkdf2_sha256") {
    return null;
  }
  if (!/^\d+$/.test(parts[1])) {
    return null;
  }
  const iterations = Number.parseInt(parts[1], 10);
  if (
    !Number.isSafeInteger(iterations) ||
    iterations < MIN_PBKDF2_ITERATIONS ||
    iterations > MAX_PBKDF2_ITERATIONS
  ) {
    return null;
  }
  const salt = fromBase64Url(parts[2]);
  const derivedKey = fromBase64Url(parts[3]);
  if (!salt || !derivedKey || salt.length < 16 || derivedKey.length !== 32) {
    return null;
  }
  return { iterations, salt, derivedKey };
}

function parseSessionTtlSec(raw: string | undefined): number {
  const trimmed = raw?.trim();
  if (!trimmed || !/^\d+$/.test(trimmed)) {
    return DEFAULT_SESSION_TTL_SEC;
  }
  const parsed = Number.parseInt(trimmed, 10);
  if (!Number.isSafeInteger(parsed)) {
    return DEFAULT_SESSION_TTL_SEC;
  }
  return Math.min(Math.max(parsed, MIN_SESSION_TTL_SEC), MAX_SESSION_TTL_SEC);
}

/** Resolve owner-authentication mode fail-closed when secrets are missing, partial or invalid. */
export function resolveOwnerAuthState(env: Env): OwnerAuthState {
  if (env.SITE_AUTH_LOCKED?.trim().toLowerCase() === "true") {
    return { mode: "locked" };
  }

  const passwordHash = env.SITE_AUTH_PASSWORD_HASH?.trim() ?? "";
  const sessionSecret = env.SITE_AUTH_SESSION_SECRET?.trim() ?? "";

  if (!passwordHash && !sessionSecret) {
    // No owner secrets: refuse rather than serve an open relay. A deploy made
    // before `npm run auth:set-password` therefore answers 503 everywhere and
    // 403 on /ws/host/* until both secrets exist. Local development can opt in
    // to the old open behaviour explicitly; a deployed Worker should never set
    // this.
    if (env.SITE_AUTH_ALLOW_OPEN?.trim().toLowerCase() === "true") {
      return { mode: "open" };
    }
    return {
      mode: "misconfigured",
      reason:
        "Owner authentication is not set up: run `npm run auth:set-password` to set SITE_AUTH_PASSWORD_HASH and SITE_AUTH_SESSION_SECRET",
    };
  }
  if (!passwordHash || !sessionSecret) {
    return {
      mode: "misconfigured",
      reason: "Both SITE_AUTH_PASSWORD_HASH and SITE_AUTH_SESSION_SECRET must be set",
    };
  }
  if (!parsePbkdf2Hash(passwordHash)) {
    return {
      mode: "misconfigured",
      reason: "Invalid SITE_AUTH_PASSWORD_HASH format",
    };
  }
  if (sessionSecret.length < 32) {
    return {
      mode: "misconfigured",
      reason: "SITE_AUTH_SESSION_SECRET must be at least 32 characters",
    };
  }

  return {
    mode: "enabled",
    passwordHash,
    sessionSecret,
    ttlSec: parseSessionTtlSec(env.SITE_AUTH_SESSION_TTL_SEC),
  };
}

export async function hashPasswordPbkdf2(
  password: string,
  iterations = MIN_PBKDF2_ITERATIONS,
): Promise<string> {
  if (iterations < MIN_PBKDF2_ITERATIONS || iterations > MAX_PBKDF2_ITERATIONS) {
    throw new Error(`PBKDF2 iterations must be between ${MIN_PBKDF2_ITERATIONS} and ${MAX_PBKDF2_ITERATIONS}`);
  }
  const salt = new Uint8Array(16);
  crypto.getRandomValues(salt);
  const keyMaterial = await crypto.subtle.importKey(
    "raw",
    new TextEncoder().encode(password),
    "PBKDF2",
    false,
    ["deriveBits"],
  );
  const bits = await crypto.subtle.deriveBits(
    {
      name: "PBKDF2",
      hash: "SHA-256",
      salt: salt as BufferSource,
      iterations,
    },
    keyMaterial,
    256,
  );
  const derived = new Uint8Array(bits);
  return `pbkdf2_sha256$${iterations}$${toBase64Url(salt)}$${toBase64Url(derived)}`;
}

export async function verifyPasswordPbkdf2(password: string, encodedHash: string): Promise<boolean> {
  const parsed = parsePbkdf2Hash(encodedHash);
  if (!parsed || password.length === 0) {
    return false;
  }
  const keyMaterial = await crypto.subtle.importKey(
    "raw",
    new TextEncoder().encode(password),
    "PBKDF2",
    false,
    ["deriveBits"],
  );
  const bits = await crypto.subtle.deriveBits(
    {
      name: "PBKDF2",
      hash: "SHA-256",
      salt: parsed.salt as BufferSource,
      iterations: parsed.iterations,
    },
    keyMaterial,
    256,
  );
  return constantTimeEqualBytes(new Uint8Array(bits), parsed.derivedKey);
}

async function importSessionHmacKey(
  secret: string,
  usages: Array<"sign" | "verify">,
): Promise<CryptoKey> {
  return crypto.subtle.importKey(
    "raw",
    new TextEncoder().encode(secret),
    { name: "HMAC", hash: "SHA-256" },
    false,
    usages,
  );
}

export async function createSessionToken(
  secret: string,
  ttlSec: number,
  nowSec = Math.floor(Date.now() / 1000),
): Promise<{ token: string; expiresAt: number }> {
  const jtiBytes = new Uint8Array(16);
  crypto.getRandomValues(jtiBytes);
  const expiresAt = nowSec + ttlSec;
  const payload = {
    v: 1,
    iat: nowSec,
    exp: expiresAt,
    jti: toBase64Url(jtiBytes),
  };
  const payloadB64 = toBase64Url(new TextEncoder().encode(JSON.stringify(payload)));
  const key = await importSessionHmacKey(secret, ["sign"]);
  const sig = new Uint8Array(
    await crypto.subtle.sign("HMAC", key, new TextEncoder().encode(payloadB64)),
  );
  return {
    token: `${payloadB64}.${toBase64Url(sig)}`,
    expiresAt,
  };
}

export async function verifySessionToken(
  token: string,
  secret: string,
  nowSec = Math.floor(Date.now() / 1000),
): Promise<{ valid: boolean; expiresAt?: number; jti?: string }> {
  const parts = token.split(".");
  if (parts.length !== 2 || !parts[0] || !parts[1]) {
    return { valid: false };
  }
  const [payloadB64, sigB64] = parts;
  const sig = fromBase64Url(sigB64);
  if (!sig || sig.length !== 32) {
    return { valid: false };
  }
  const key = await importSessionHmacKey(secret, ["verify"]);
  const ok = await crypto.subtle.verify(
    "HMAC",
    key,
    sig as BufferSource,
    new TextEncoder().encode(payloadB64),
  );
  if (!ok) {
    return { valid: false };
  }
  const payloadBytes = fromBase64Url(payloadB64);
  if (!payloadBytes) {
    return { valid: false };
  }
  let parsed: { v?: unknown; iat?: unknown; exp?: unknown; jti?: unknown };
  try {
    parsed = JSON.parse(new TextDecoder().decode(payloadBytes)) as {
      v?: unknown;
      iat?: unknown;
      exp?: unknown;
      jti?: unknown;
    };
  } catch {
    return { valid: false };
  }
  if (
    parsed.v !== 1 ||
    typeof parsed.iat !== "number" ||
    typeof parsed.exp !== "number" ||
    !Number.isFinite(parsed.iat) ||
    !Number.isFinite(parsed.exp) ||
    typeof parsed.jti !== "string" ||
    !SESSION_JTI_RE.test(parsed.jti)
  ) {
    return { valid: false };
  }
  if (parsed.exp <= nowSec || parsed.iat > nowSec + 60) {
    return { valid: false };
  }
  return { valid: true, expiresAt: parsed.exp, jti: parsed.jti };
}

export function sessionCookieName(url: URL): string {
  return url.protocol === "https:" ? "__Host-operon_session" : "operon_session";
}

export function formatSetSessionCookie(token: string, ttlSec: number, url: URL): string {
  const name = sessionCookieName(url);
  const parts = [
    `${name}=${token}`,
    "HttpOnly",
    "SameSite=Strict",
    "Path=/",
    `Max-Age=${ttlSec}`,
  ];
  if (url.protocol === "https:") {
    parts.splice(2, 0, "Secure");
  }
  return parts.join("; ");
}

export function formatClearSessionCookie(url: URL): string {
  const name = sessionCookieName(url);
  const parts = [`${name}=`, "HttpOnly", "SameSite=Strict", "Path=/", "Max-Age=0"];
  if (url.protocol === "https:") {
    parts.splice(2, 0, "Secure");
  }
  return parts.join("; ");
}

function parseCookies(cookieHeader: string | null): Map<string, string> {
  const map = new Map<string, string>();
  if (!cookieHeader) {
    return map;
  }
  for (const segment of cookieHeader.split(";")) {
    const idx = segment.indexOf("=");
    if (idx <= 0) {
      continue;
    }
    const key = segment.slice(0, idx).trim();
    const val = segment.slice(idx + 1).trim();
    if (key) {
      map.set(key, val);
    }
  }
  return map;
}

export function extractSessionToken(request: Request, url: URL): string | null {
  const cookies = parseCookies(request.headers.get("Cookie"));
  const cookieToken = cookies.get(sessionCookieName(url));
  if (cookieToken) {
    return cookieToken;
  }
  const auth = request.headers.get("Authorization");
  if (!auth) {
    return null;
  }
  const match = /^Bearer\s+([A-Za-z0-9._-]+)\s*$/i.exec(auth);
  return match ? match[1] : null;
}

export function checkSameOriginForBrowser(request: Request, url: URL): boolean {
  const fetchSite = request.headers.get("Sec-Fetch-Site")?.trim().toLowerCase();
  if (fetchSite === "cross-site") {
    return false;
  }
  const origin = request.headers.get("Origin");
  if (!origin) {
    return true;
  }
  return origin === url.origin;
}

export async function clientIpHash(request: Request): Promise<string> {
  // Only trust Cloudflare's edge-populated CF-Connecting-IP header; X-Forwarded-For
  // is client-spoofable and cannot be relied upon for rate limiting.
  const cfIp = request.headers.get("CF-Connecting-IP")?.trim();
  const rawIp = cfIp || "unknown";
  const digest = await crypto.subtle.digest("SHA-256", new TextEncoder().encode(`operon-ip-v1:${rawIp}`));
  const bytes = new Uint8Array(digest);
  let hex = "";
  for (let i = 0; i < bytes.length; i += 1) {
    hex += bytes[i].toString(16).padStart(2, "0");
  }
  return hex;
}

export type PageLanguage = "ja" | "en" | "ko";

/** The reader's most wanted language among the three, else Japanese. */
export function pageLanguage(request: Request): PageLanguage {
  const wanted = (request.headers.get("Accept-Language") ?? "")
    .split(",")
    .map((entry) => {
      const [tag, ...parameters] = entry.trim().toLowerCase().split(";");
      const q = parameters.map((p) => p.trim()).find((p) => p.startsWith("q="));
      return { primary: tag.trim().split("-")[0], weight: q ? Number(q.slice(2)) : 1 };
    })
    .filter((entry) => entry.weight > 0)
    .sort((a, b) => b.weight - a.weight);
  for (const { primary } of wanted) {
    if (primary === "ja" || primary === "en" || primary === "ko") {
      return primary;
    }
  }
  return "ja";
}

// The Worker's own two pages. The app's words are in public/i18n.js, which this
// build does not reach.
const PAGE_WORDS = {
  ja: {
    signInTitle: "サインイン",
    ownerRequired: "オーナー認証が必要です",
    locked: "ロック中",
    signInHeading: "リレーにサインイン",
    signInText: "このリレーはオーナー認証で保護されています。オーナーパスワードを入力してください。",
    password: "オーナーパスワード",
    passwordHint: "オーナーパスワードを入力してください。",
    signIn: "サインイン",
    accessLocked: "アクセスがロックされています (503)",
    lockedHeading: "リレーはロックされています",
    misconfigured: "オーナー認証の設定が不足しているか、正しくありません。",
    noPassword: "オーナーパスワードを設定するまでロックされます。",
    howToUnlock:
      "手元の <code>relay/</code> で <code>npm run auth:set-password</code> を実行して、パスワードを設定してください。",
  },
  en: {
    signInTitle: "Sign in",
    ownerRequired: "Owner sign-in required",
    locked: "Locked",
    signInHeading: "Sign in to your relay",
    signInText: "This relay is protected. Enter your owner password.",
    password: "Owner password",
    passwordHint: "Enter your owner password.",
    signIn: "Sign in",
    accessLocked: "Access locked (503)",
    lockedHeading: "Relay is locked",
    misconfigured: "Owner authentication is incomplete or invalid.",
    noPassword: "Locked until you set an owner password.",
    howToUnlock:
      "Run <code>npm run auth:set-password</code> in your local <code>relay/</code> directory to set the password.",
  },
  ko: {
    signInTitle: "로그인",
    ownerRequired: "소유자 인증 필요",
    locked: "잠김",
    signInHeading: "릴레이에 로그인",
    signInText: "이 릴레이는 소유자 인증으로 보호됩니다. 소유자 비밀번호를 입력하세요.",
    password: "소유자 비밀번호",
    passwordHint: "소유자 비밀번호를 입력하세요.",
    signIn: "로그인",
    accessLocked: "접근이 잠겼습니다 (503)",
    lockedHeading: "릴레이가 잠겨 있습니다",
    misconfigured: "소유자 인증 설정이 없거나 올바르지 않습니다.",
    noPassword: "소유자 비밀번호를 설정할 때까지 잠깁니다.",
    howToUnlock:
      "로컬 <code>relay/</code> 디렉터리에서 <code>npm run auth:set-password</code>를 실행해 비밀번호를 설정하세요.",
  },
} as const;

export function renderLoginHtml(lang: PageLanguage): string {
  const words = PAGE_WORDS[lang];
  return `<!DOCTYPE html>
<html lang="${lang}">
<head>
  <meta charset="utf-8">
  <meta name="viewport" content="width=device-width, initial-scale=1, viewport-fit=cover">
  <meta name="theme-color" content="#1B1B1B">
  <title>Operon Remote — ${words.signInTitle}</title>
  <link rel="stylesheet" href="/styles.css">
  <link rel="icon" href="/icon-192.png">
</head>
<body>
  <div class="app-shell">
    <header class="topbar">
      <div class="brand">
        <span class="brand-dot" data-state="offline"></span>
        <div>
          <div class="brand-title">Operon Remote</div>
          <div class="brand-sub">${words.ownerRequired}</div>
        </div>
      </div>
      <span class="mode-badge warning">${words.locked}</span>
    </header>
    <main class="panel stack">
      <section class="card stack">
        <h1>${words.signInHeading}</h1>
        <p class="muted">${words.signInText}</p>
        <form id="login-form" class="stack">
          <label class="field">
            <span>${words.password}</span>
            <input id="login-password" type="password" autocomplete="current-password" required autofocus placeholder="${words.passwordHint}">
          </label>
          <button type="submit" class="btn-primary" id="login-submit">${words.signIn}</button>
        </form>
        <p class="error-banner hidden" id="login-error"></p>
      </section>
    </main>
  </div>
  <script type="module" src="/login.js"></script>
</body>
</html>`;
}

export function renderLockedHtml(reason: string | undefined, lang: PageLanguage): string {
  const words = PAGE_WORDS[lang];
  const detail = reason ? words.misconfigured : words.noPassword;
  return `<!DOCTYPE html>
<html lang="${lang}">
<head>
  <meta charset="utf-8">
  <meta name="viewport" content="width=device-width, initial-scale=1, viewport-fit=cover">
  <meta name="theme-color" content="#1B1B1B">
  <title>Operon Remote — ${words.locked}</title>
  <link rel="stylesheet" href="/styles.css">
</head>
<body>
  <div class="app-shell">
    <header class="topbar">
      <div class="brand">
        <span class="brand-dot" data-state="error"></span>
        <div>
          <div class="brand-title">Operon Remote</div>
          <div class="brand-sub">${words.accessLocked}</div>
        </div>
      </div>
      <span class="mode-badge locked">${words.locked}</span>
    </header>
    <main class="panel stack">
      <section class="card stack">
        <h1>${words.lockedHeading}</h1>
        <p class="muted">${detail}</p>
        <p class="muted">${words.howToUnlock}</p>
      </section>
    </main>
  </div>
</body>
</html>`;
}
