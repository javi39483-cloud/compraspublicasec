// Service worker de la versión web/PWA (solo se registra en navegador,
// nunca en la app nativa de escritorio ni en el APK).
const CACHE = "compraspublicasec-v1";
const SHELL = ["/", "/index.html", "/manifest.webmanifest", "/icon-192.png", "/icon-512.png"];

self.addEventListener("install", (evento) => {
  evento.waitUntil(
    caches
      .open(CACHE)
      .then((cache) => cache.addAll(SHELL))
      .then(() => self.skipWaiting())
      .catch(() => undefined),
  );
});

self.addEventListener("activate", (evento) => {
  evento.waitUntil(
    caches
      .keys()
      .then((claves) =>
        Promise.all(
          claves.filter((clave) => clave !== CACHE).map((clave) => caches.delete(clave)),
        ),
      )
      .then(() => self.clients.claim()),
  );
});

self.addEventListener("fetch", (evento) => {
  const { request } = evento;
  if (request.method !== "GET") return;
  const url = new URL(request.url);
  // Las consultas a las APIs (SERCOP/SOCE/SRI y servidor web local) nunca
  // se cachean: van siempre a la red.
  if (url.pathname.startsWith("/api/") || url.origin !== self.location.origin) return;
  if (request.mode === "navigate") {
    // Navegación: red primero, caché como respaldo sin conexión.
    evento.respondWith(
      fetch(request)
        .then((respuesta) => {
          const copia = respuesta.clone();
          caches.open(CACHE).then((cache) => cache.put("/index.html", copia));
          return respuesta;
        })
        .catch(() => caches.match("/index.html")),
    );
    return;
  }
  // Estáticos del mismo origen: caché primero.
  evento.respondWith(
    caches.match(request).then(
      (enCache) =>
        enCache ??
        fetch(request).then((respuesta) => {
          const copia = respuesta.clone();
          caches.open(CACHE).then((cache) => cache.put(request, copia));
          return respuesta;
        }),
    ),
  );
});
