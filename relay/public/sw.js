const CACHE_NAME = "operon-remote-v4";
const CACHEABLE_ASSETS = new Set([
  "/",
  "/styles.css",
  "/app.js",
  "/crypto.js",
  "/connection-watch.js",
  "/terminal-files.js",
  "/manifest.webmanifest",
]);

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
  event.waitUntil(
    self.registration.showNotification("Operon", {
      body: "An agent session needs your review or input.",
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
