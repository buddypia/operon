const CACHE_NAME = "operon-remote-v5";
const CACHEABLE_ASSETS = new Set([
  "/",
  "/styles.css",
  "/app.js",
  "/crypto.js",
  "/connection-watch.js",
  "/terminal-files.js",
  "/i18n.js",
  "/manifest.webmanifest",
  "/icon-192.png",
  "/icon-512.png",
  "/apple-touch-icon.png",
]);

// A push carries no payload and this worker is not a module, so its one
// sentence lives here.
const PUSH_BODY = {
  ja: "対応が必要なセッションがあります。",
  en: "A session needs you.",
  ko: "확인이 필요한 세션이 있습니다.",
};

self.addEventListener("install", (event) => {
  event.waitUntil(self.skipWaiting());
});

self.addEventListener("activate", (event) => {
  event.waitUntil(
    caches
      .keys()
      .then((keys) => Promise.all(keys.filter((k) => k !== CACHE_NAME).map((k) => caches.delete(k))))
      .then(() => self.clients.claim()),
  );
});

self.addEventListener("fetch", (event) => {
  const url = new URL(event.request.url);
  if (event.request.method !== "GET" || url.pathname.startsWith("/api/") || url.pathname.startsWith("/ws/")) {
    return;
  }
  // Network-first and strict no-store compliance ensure owner-auth sessions are never cached on disk.
  event.respondWith(
    fetch(event.request)
      .then((response) => {
        const cacheControl = (response.headers.get("Cache-Control") || "").toLowerCase();
        if (response.ok && CACHEABLE_ASSETS.has(url.pathname) && !cacheControl.includes("no-store")) {
          const copy = response.clone();
          caches.open(CACHE_NAME).then((cache) => cache.put(event.request, copy)).catch(() => {});
        }
        return response;
      })
      .catch(() => caches.match(event.request)),
  );
});

self.addEventListener("push", (event) => {
  const language = String(self.navigator.language || "").toLowerCase().split("-")[0];
  event.waitUntil(
    self.registration.showNotification("Operon", {
      body: PUSH_BODY[language] || PUSH_BODY.ja,
      icon: "/icon-192.png",
      tag: "operon-waiting",
      renotify: true,
    }),
  );
});

self.addEventListener("notificationclick", (event) => {
  event.notification.close();
  event.waitUntil(
    self.clients.matchAll({ type: "window", includeUncontrolled: true }).then((clients) => {
      if (clients.length > 0) {
        return clients[0].focus();
      }
      return self.clients.openWindow("/");
    }),
  );
});
