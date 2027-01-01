import test from "node:test";
import assert from "node:assert/strict";
import worker, { ChannelRelay } from "../src/index.ts";
import { hashPasswordPbkdf2 } from "../src/auth.ts";

function createWorkerTestHarness(extraEnv = {}, initialNow = 10_000) {
  let nowSec = initialNow;
  const doInstances = new Map();

  function getOrCreateDo(name) {
    if (doInstances.has(name)) {
      return doInstances.get(name);
    }
    const store = new Map();
    const sockets = new Set();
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
    const instance = new ChannelRelay(ctx, env, () => nowSec, () => {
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
      return {
        clientSocket: sock,
        serverSocket: sock,
        response: new Response("ws-upgraded", { status: 200 }),
      };
    });
    doInstances.set(name, instance);
    return instance;
  }

  const env = {
    CHANNELS: {
      idFromName(name) {
        return String(name);
      },
      get(id) {
        return getOrCreateDo(String(id));
      },
    },
    ASSETS: {
      async fetch(req) {
        const pathname = new URL(req.url).pathname;
        if (pathname === "/" || pathname === "/index.html") {
          return new Response("<html>dashboard</html>", {
            status: 200,
            headers: { "Content-Type": "text/html; charset=utf-8" },
          });
        }
        if (pathname === "/app.js" || pathname === "/login.js" || pathname === "/crypto.js" || pathname === "/sw.js") {
          return new Response(`// asset ${pathname}`, {
            status: 200,
            headers: { "Content-Type": "application/javascript; charset=utf-8" },
          });
        }
        if (pathname === "/styles.css") {
          return new Response("body {}", {
            status: 200,
            headers: { "Content-Type": "text/css; charset=utf-8" },
          });
        }
        if (pathname === "/manifest.webmanifest") {
          return new Response("{}", {
            status: 200,
            headers: { "Content-Type": "application/manifest+json" },
          });
        }
        if (pathname === "/i18n.js" || pathname.endsWith(".png")) {
          return new Response("asset", { status: 200 });
        }
        return new Response("Not Found", { status: 404 });
      },
    },
    ...extraEnv,
  };

  return {
    env,
    setNow(next) {
      nowSec = next;
    },
    fetch(req) {
      return worker.fetch(req, env);
    },
  };
}

function extractCookiePair(setCookieHeader) {
  assert.ok(setCookieHeader, "expected Set-Cookie header");
  return setCookieHeader.split(";")[0];
}

test("0. No owner secrets fails closed: 503 everywhere, 403 on /ws/host", async () => {
  const harness = createWorkerTestHarness({ RELAY_DEPLOY_TOKEN: "deploy-token" });
  const rootRes = await harness.fetch(new Request("https://relay.test/"));
  assert.equal(rootRes.status, 503);
  assert.ok(!(await rootRes.text()).includes("dashboard"));

  const statusRes = await harness.fetch(new Request("https://relay.test/api/auth/status"));
  assert.equal(statusRes.status, 200);
  assert.deepEqual(await statusRes.json(), {
    authRequired: true,
    authenticated: false,
    locked: false,
    misconfigured: true,
  });

  const health = await harness.fetch(new Request("https://relay.test/api/health"));
  assert.equal(health.status, 503);

  const host = await harness.fetch(
    new Request(`https://relay.test/ws/host/${"ab".repeat(32)}`, {
      headers: { Upgrade: "websocket", "X-Operon-Relay-Token": "deploy-token" },
    }),
  );
  assert.equal(host.status, 403);

  const client = await harness.fetch(
    new Request(`https://relay.test/ws/client/${"ab".repeat(32)}`, {
      headers: { Upgrade: "websocket" },
    }),
  );
  assert.equal(client.status, 503);

  // Anything but the literal opt-in stays closed.
  for (const value of ["", "1", "yes", "false"]) {
    const other = createWorkerTestHarness({ SITE_AUTH_ALLOW_OPEN: value });
    const res = await other.fetch(new Request("https://relay.test/"));
    assert.equal(res.status, 503, `SITE_AUTH_ALLOW_OPEN=${JSON.stringify(value)}`);
  }
});

test("1. Open mode (explicit local opt-in) preserves OSS behavior and adds security headers to assets", async () => {
  const harness = createWorkerTestHarness({ SITE_AUTH_ALLOW_OPEN: "true" });
  const rootRes = await harness.fetch(new Request("https://relay.test/"));
  assert.equal(rootRes.status, 200);
  assert.equal(await rootRes.text(), "<html>dashboard</html>");
  assert.equal(rootRes.headers.get("X-Frame-Options"), "DENY");
  assert.ok(rootRes.headers.get("Content-Security-Policy"));

  const statusRes = await harness.fetch(new Request("https://relay.test/api/auth/status"));
  assert.equal(statusRes.status, 200);
  assert.deepEqual(await statusRes.json(), { authRequired: false, authenticated: true });
});

test("2. Fail-closed 503 when SITE_AUTH_LOCKED=true or partial/malformed secrets", async () => {
  const locked = createWorkerTestHarness({ SITE_AUTH_LOCKED: "true" });
  const lockedRoot = await locked.fetch(
    new Request("https://relay.test/", { headers: { "Accept-Language": "en" } }),
  );
  assert.equal(lockedRoot.status, 503);
  assert.equal(lockedRoot.headers.get("Cache-Control"), "no-store");
  assert.match(await lockedRoot.text(), /Relay is locked/);

  const lockedStatus = await locked.fetch(new Request("https://relay.test/api/auth/status"));
  assert.deepEqual(await lockedStatus.json(), {
    authRequired: true,
    authenticated: false,
    locked: true,
    misconfigured: false,
  });

  const ch = "ab".repeat(32);
  const lockedHost = await locked.fetch(
    new Request(`https://relay.test/ws/host/${ch}`, { headers: { Upgrade: "websocket" } }),
  );
  assert.equal(lockedHost.status, 403);

  const partial = createWorkerTestHarness({
    SITE_AUTH_SESSION_SECRET: "s".repeat(48),
  });
  const partialHealth = await partial.fetch(new Request("https://relay.test/api/health"));
  assert.equal(partialHealth.status, 503);
});

test("3-9. Owner auth gate enforces login, CSRF origin check, brute-force lockout, cookies, native tokens, logout, and fail-closed deploy token", async () => {
  const password = "correct-horse-battery-staple-99";
  const passwordHash = await hashPasswordPbkdf2(password, 100_000);
  const sessionSecret = "secret-key-material-at-least-32-bytes-long";
  const deployToken = "deploy-token-0123456789abcdef0123456789abcdef";

  const harness = createWorkerTestHarness({
    SITE_AUTH_PASSWORD_HASH: passwordHash,
    SITE_AUTH_SESSION_SECRET: sessionSecret,
    RELAY_DEPLOY_TOKEN: deployToken,
  });

  // 3. Unauthenticated GET / serves login HTML; protected assets & APIs return 401
  const loginPage = await harness.fetch(
    new Request("https://relay.test/", { headers: { "Accept-Language": "en-US,en;q=0.9" } }),
  );
  assert.equal(loginPage.status, 200);
  assert.equal(loginPage.headers.get("Cache-Control"), "no-store");
  assert.match(await loginPage.text(), /Sign in to your relay/);

  const publicCss = await harness.fetch(new Request("https://relay.test/styles.css"));
  assert.equal(publicCss.status, 200);
  for (const path of ["/login.js", "/i18n.js", "/icon-192.png", "/icon-512.png", "/apple-touch-icon.png"]) {
    const res = await harness.fetch(new Request(`https://relay.test${path}`));
    assert.equal(res.status, 200, `expected ${path} to be public`);
  }

  const ch = "cd".repeat(32);
  for (const path of ["/index.html", "/app.js", "/crypto.js", "/sw.js", "/manifest.webmanifest", "/api/health", "/api/push/vapid-public-key", `/ws/client/${ch}`]) {
    const res = await harness.fetch(new Request(`https://relay.test${path}`));
    assert.equal(res.status, 401, `expected 401 for unauthenticated ${path}`);
  }

  // 4. Cross-origin CSRF attempt rejected with 403
  const csrfRes = await harness.fetch(
    new Request("https://relay.test/api/auth/login", {
      method: "POST",
      headers: {
        Origin: "https://evil.example",
        "Content-Type": "application/json",
      },
      body: JSON.stringify({ password }),
    }),
  );
  assert.equal(csrfRes.status, 403);

  // 5. Wrong password attempts + brute-force lockout after 5 failures
  for (let i = 1; i <= 4; i += 1) {
    const badRes = await harness.fetch(
      new Request("https://relay.test/api/auth/login", {
        method: "POST",
        headers: {
          Origin: "https://relay.test",
          "Content-Type": "application/json",
          "CF-Connecting-IP": "203.0.113.10",
        },
        body: JSON.stringify({ password: "wrong-password" }),
      }),
    );
    assert.equal(badRes.status, 401);
  }
  const fifthBad = await harness.fetch(
    new Request("https://relay.test/api/auth/login", {
      method: "POST",
      headers: {
        Origin: "https://relay.test",
        "Content-Type": "application/json",
        "CF-Connecting-IP": "203.0.113.10",
      },
      body: JSON.stringify({ password: "wrong-password" }),
    }),
  );
  assert.equal(fifthBad.status, 429);
  assert.ok(fifthBad.headers.get("Retry-After"));

  // Even the real password from locked IP gets 429 until lockout expires
  const lockedAttempt = await harness.fetch(
    new Request("https://relay.test/api/auth/login", {
      method: "POST",
      headers: {
        Origin: "https://relay.test",
        "Content-Type": "application/json",
        "CF-Connecting-IP": "203.0.113.10",
      },
      body: JSON.stringify({ password }),
    }),
  );
  assert.equal(lockedAttempt.status, 429);

  // 6. Valid browser login from another IP sets HttpOnly; Secure; SameSite=Strict __Host- cookie and omits sessionToken
  const okLogin = await harness.fetch(
    new Request("https://relay.test/api/auth/login", {
      method: "POST",
      headers: {
        Origin: "https://relay.test",
        "Content-Type": "application/json",
        "CF-Connecting-IP": "203.0.113.20",
      },
      body: JSON.stringify({ password }),
    }),
  );
  assert.equal(okLogin.status, 200);
  const setCookie = okLogin.headers.get("Set-Cookie");
  assert.match(setCookie, /^__Host-operon_session=/);
  assert.match(setCookie, /HttpOnly/);
  assert.match(setCookie, /Secure/);
  assert.match(setCookie, /SameSite=Strict/);
  const okBody = await okLogin.json();
  assert.equal(okBody.ok, true);
  assert.equal("sessionToken" in okBody, false);

  const cookieHeader = extractCookiePair(setCookie);
  const authedRoot = await harness.fetch(
    new Request("https://relay.test/", { headers: { Cookie: cookieHeader } }),
  );
  assert.equal(authedRoot.status, 200);
  assert.equal(authedRoot.headers.get("Cache-Control"), "no-store");
  assert.equal(await authedRoot.text(), "<html>dashboard</html>");

  const authedAppJs = await harness.fetch(
    new Request("https://relay.test/app.js", { headers: { Cookie: cookieHeader } }),
  );
  assert.equal(authedAppJs.status, 200);

  const authedHealth = await harness.fetch(
    new Request("https://relay.test/api/health", { headers: { Cookie: cookieHeader } }),
  );
  assert.equal(authedHealth.status, 200);
  assert.equal((await authedHealth.json()).authRequired, true);

  // 7. Native client login returns bearer sessionToken which grants API & WS access
  const nativeLogin = await harness.fetch(
    new Request("https://relay.test/api/auth/login", {
      method: "POST",
      headers: {
        "Content-Type": "application/json",
        "X-Operon-Client": "native",
        "CF-Connecting-IP": "203.0.113.30",
      },
      body: JSON.stringify({ password }),
    }),
  );
  assert.equal(nativeLogin.status, 200);
  const nativeBody = await nativeLogin.json();
  assert.equal(typeof nativeBody.sessionToken, "string");
  assert.ok(nativeBody.sessionToken.length > 20);

  const nativeHealth = await harness.fetch(
    new Request("https://relay.test/api/health", {
      headers: { Authorization: `Bearer ${nativeBody.sessionToken}` },
    }),
  );
  assert.equal(nativeHealth.status, 200);

  // 8. Logout clears cookie with Max-Age=0 and revokes the session jti server-side
  const logoutRes = await harness.fetch(
    new Request("https://relay.test/api/auth/logout", {
      method: "POST",
      headers: { Origin: "https://relay.test", Cookie: cookieHeader },
    }),
  );
  assert.equal(logoutRes.status, 200);
  assert.match(logoutRes.headers.get("Set-Cookie"), /Max-Age=0/);

  const postLogoutCookieHealth = await harness.fetch(
    new Request("https://relay.test/api/health", { headers: { Cookie: cookieHeader } }),
  );
  assert.equal(postLogoutCookieHealth.status, 401);

  const postLogoutCookieRoot = await harness.fetch(
    new Request("https://relay.test/", { headers: { Cookie: cookieHeader, "Accept-Language": "en" } }),
  );
  assert.equal(postLogoutCookieRoot.status, 200);
  assert.match(await postLogoutCookieRoot.text(), /Sign in to your relay/);

  const nativeLogout = await harness.fetch(
    new Request("https://relay.test/api/auth/logout", {
      method: "POST",
      headers: { Authorization: `Bearer ${nativeBody.sessionToken}` },
    }),
  );
  assert.equal(nativeLogout.status, 200);
  const postLogoutNativeHealth = await harness.fetch(
    new Request("https://relay.test/api/health", {
      headers: { Authorization: `Bearer ${nativeBody.sessionToken}` },
    }),
  );
  assert.equal(postLogoutNativeHealth.status, 401);
  const postLogoutNativeWs = await harness.fetch(
    new Request(`https://relay.test/ws/client/${ch}`, {
      headers: {
        Upgrade: "websocket",
        Authorization: `Bearer ${nativeBody.sessionToken}`,
      },
    }),
  );
  assert.equal(postLogoutNativeWs.status, 401);

  // 9. /ws/host/:channelId fails closed when RELAY_DEPLOY_TOKEN missing or invalid, allows valid token without browser cookie
  const badDeployWs = await harness.fetch(
    new Request(`https://relay.test/ws/host/${ch}`, {
      headers: {
        Upgrade: "websocket",
        Authorization: `Bearer ${"f".repeat(64)}`,
        "X-Operon-Relay-Token": "wrong-token",
      },
    }),
  );
  assert.equal(badDeployWs.status, 403);

  const missingDeployHarness = createWorkerTestHarness({
    SITE_AUTH_PASSWORD_HASH: passwordHash,
    SITE_AUTH_SESSION_SECRET: sessionSecret,
  });
  const noDeployTokenWs = await missingDeployHarness.fetch(
    new Request(`https://relay.test/ws/host/${ch}`, {
      headers: {
        Upgrade: "websocket",
        Authorization: `Bearer ${"f".repeat(64)}`,
      },
    }),
  );
  assert.equal(noDeployTokenWs.status, 403);

  const validHostWs = await harness.fetch(
    new Request(`https://relay.test/ws/host/${ch}`, {
      headers: {
        Upgrade: "websocket",
        Authorization: `Bearer ${"f".repeat(64)}`,
        "X-Operon-Relay-Token": deployToken,
      },
    }),
  );
  assert.equal(validHostWs.status, 200);
});

test("10. Security hardening: login limits, PBKDF2 ceiling, Sec-Fetch-Site CSWSH/CSRF, CSP connect-src, and /login redirect headers", async () => {
  const password = "correct-horse-battery-staple-99";
  const passwordHash = await hashPasswordPbkdf2(password, 100_000);
  const sessionSecret = "secret-key-material-at-least-32-bytes-long";
  const ch = "ef".repeat(32);

  // PBKDF2 iterations > 100_000 fail closed as misconfigured (503) to match Workers hard limit
  const overIterHash = `pbkdf2_sha256$200000$${"A".repeat(22)}$${"B".repeat(43)}`;
  const misconfigured = createWorkerTestHarness({
    SITE_AUTH_PASSWORD_HASH: overIterHash,
    SITE_AUTH_SESSION_SECRET: sessionSecret,
  });
  const overIterRes = await misconfigured.fetch(new Request("https://relay.test/api/health"));
  assert.equal(overIterRes.status, 503);

  const harness = createWorkerTestHarness({
    SITE_AUTH_PASSWORD_HASH: passwordHash,
    SITE_AUTH_SESSION_SECRET: sessionSecret,
  });

  // Oversized login body returns 413 before JSON parsing or PBKDF2
  const hugeBodyRes = await harness.fetch(
    new Request("https://relay.test/api/auth/login", {
      method: "POST",
      headers: {
        Origin: "https://relay.test",
        "Content-Type": "application/json",
      },
      body: JSON.stringify({ password: "x".repeat(5_000) }),
    }),
  );
  assert.equal(hugeBodyRes.status, 413);

  // Password > 1024 chars inside body limit returns 400 before PBKDF2
  const longPwRes = await harness.fetch(
    new Request("https://relay.test/api/auth/login", {
      method: "POST",
      headers: {
        Origin: "https://relay.test",
        "Content-Type": "application/json",
      },
      body: JSON.stringify({ password: "p".repeat(1_025) }),
    }),
  );
  assert.equal(longPwRes.status, 400);

  // Sec-Fetch-Site: cross-site is rejected even without Origin header
  const crossSiteLogin = await harness.fetch(
    new Request("https://relay.test/api/auth/login", {
      method: "POST",
      headers: {
        "Sec-Fetch-Site": "cross-site",
        "Content-Type": "application/json",
      },
      body: JSON.stringify({ password }),
    }),
  );
  assert.equal(crossSiteLogin.status, 403);

  const crossSiteLogout = await harness.fetch(
    new Request("https://relay.test/api/auth/logout", {
      method: "POST",
      headers: { "Sec-Fetch-Site": "cross-site" },
    }),
  );
  assert.equal(crossSiteLogout.status, 403);

  const okLogin = await harness.fetch(
    new Request("https://relay.test/api/auth/login", {
      method: "POST",
      headers: {
        Origin: "https://relay.test",
        "Content-Type": "application/json",
      },
      body: JSON.stringify({ password }),
    }),
  );
  assert.equal(okLogin.status, 200);
  const cookieHeader = extractCookiePair(okLogin.headers.get("Set-Cookie"));

  // CSP binds connect-src to the request host over wss: (no ws: or wildcard wss:)
  const csp = okLogin.headers.get("Content-Security-Policy") ?? "";
  assert.ok(csp.includes("connect-src 'self' wss://relay.test;"), `unexpected CSP: ${csp}`);
  assert.ok(!csp.includes(" ws:"), `unexpected ws: in CSP: ${csp}`);

  // Cross-site push subscribe and client WS (CSWSH) are rejected with 403
  const crossSitePush = await harness.fetch(
    new Request("https://relay.test/api/push/subscribe", {
      method: "POST",
      headers: {
        Cookie: cookieHeader,
        "Sec-Fetch-Site": "cross-site",
        "Content-Type": "application/json",
      },
      body: JSON.stringify({
        channelId: ch,
        clientAllowHash: "11".repeat(32),
        subscription: { endpoint: "https://fcm.googleapis.com/fcm/send/test" },
      }),
    }),
  );
  assert.equal(crossSitePush.status, 403);

  const crossSiteWs = await harness.fetch(
    new Request(`https://relay.test/ws/client/${ch}`, {
      headers: {
        Cookie: cookieHeader,
        Upgrade: "websocket",
        "Sec-Fetch-Site": "cross-site",
      },
    }),
  );
  assert.equal(crossSiteWs.status, 403);

  const evilOriginWs = await harness.fetch(
    new Request(`https://relay.test/ws/client/${ch}`, {
      headers: {
        Cookie: cookieHeader,
        Upgrade: "websocket",
        Origin: "https://evil.example",
      },
    }),
  );
  assert.equal(evilOriginWs.status, 403);

  // Authenticated GET /login redirect carries security headers and no-store
  const loginRedirect = await harness.fetch(
    new Request("https://relay.test/login", {
      headers: { Cookie: cookieHeader },
    }),
  );
  assert.equal(loginRedirect.status, 302);
  assert.equal(loginRedirect.headers.get("Cache-Control"), "no-store");
  assert.equal(loginRedirect.headers.get("X-Frame-Options"), "DENY");
  assert.ok(loginRedirect.headers.get("Content-Security-Policy")?.includes("wss://relay.test"));
});

test("11. The sign-in and locked pages speak the request's language, Japanese by default", async () => {
  const locked = createWorkerTestHarness({ SITE_AUTH_LOCKED: "true" });
  for (const [header, lang, heading] of [
    [undefined, "ja", "リレーはロックされています"],
    ["fr-FR,ko;q=0.8,en;q=0.5", "ko", "릴레이가 잠겨 있습니다"],
    ["ko;q=0.3,en;q=0.9", "en", "Relay is locked"],
  ]) {
    const headers = header ? { "Accept-Language": header } : {};
    const html = await (await locked.fetch(new Request("https://relay.test/", { headers }))).text();
    assert.ok(html.includes(`<html lang="${lang}">`), header);
    assert.ok(html.includes(heading), header);
  }
});

test("12. Change 453: COOP/CORP headers, ignore X-Forwarded-For, and global limit 200 avoids locking other IPs", async () => {
  const password = "correct-horse-battery-staple-99";
  const passwordHash = await hashPasswordPbkdf2(password, 100_000);
  const sessionSecret = "secret-key-material-at-least-32-bytes-long";
  const harness = createWorkerTestHarness({
    SITE_AUTH_PASSWORD_HASH: passwordHash,
    SITE_AUTH_SESSION_SECRET: sessionSecret,
  });

  const statusRes = await harness.fetch(new Request("https://relay.test/api/auth/status"));
  assert.equal(statusRes.headers.get("Cross-Origin-Opener-Policy"), "same-origin");
  assert.equal(statusRes.headers.get("Cross-Origin-Resource-Policy"), "same-origin");

  // Spoofed X-Forwarded-For does not escape per-IP lockout keyed strictly on CF-Connecting-IP.
  for (let i = 0; i < 5; i += 1) {
    const res = await harness.fetch(
      new Request("https://relay.test/api/auth/login", {
        method: "POST",
        headers: {
          Origin: "https://relay.test",
          "Content-Type": "application/json",
          "CF-Connecting-IP": "198.51.100.10",
          "X-Forwarded-For": `203.0.113.${i + 1}`,
        },
        body: JSON.stringify({ password: "wrong-password" }),
      }),
    );
    assert.equal(res.status, i < 4 ? 401 : 429);
  }
  const lockedSameCfIp = await harness.fetch(
    new Request("https://relay.test/api/auth/login", {
      method: "POST",
      headers: {
        Origin: "https://relay.test",
        "Content-Type": "application/json",
        "CF-Connecting-IP": "198.51.100.10",
        "X-Forwarded-For": "203.0.113.250",
      },
      body: JSON.stringify({ password }),
    }),
  );
  assert.equal(lockedSameCfIp.status, 429);

  // 20 total failures across 4 attacker IPs do not lock out a separate legitimate IP.
  for (let ip = 1; ip <= 4; ip += 1) {
    for (let attempt = 0; attempt < 5; attempt += 1) {
      const res = await harness.fetch(
        new Request("https://relay.test/api/auth/login", {
          method: "POST",
          headers: {
            Origin: "https://relay.test",
            "Content-Type": "application/json",
            "CF-Connecting-IP": `198.51.100.${20 + ip}`,
          },
          body: JSON.stringify({ password: "wrong-password" }),
        }),
      );
      assert.equal(res.status, attempt < 4 ? 401 : 429);
    }
  }
  const legitRes = await harness.fetch(
    new Request("https://relay.test/api/auth/login", {
      method: "POST",
      headers: {
        Origin: "https://relay.test",
        "Content-Type": "application/json",
        "CF-Connecting-IP": "203.0.113.99",
      },
      body: JSON.stringify({ password }),
    }),
  );
  assert.equal(legitRes.status, 200);
});
