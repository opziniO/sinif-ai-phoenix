// ============================================================
// sw.js — Service Worker (Çevrimdışı Önbellek + Güncelleme)
// Her güncellemede APP_VERSION değerini version.js ile aynı yap.
// ============================================================

const APP_VERSION = "1.0.1";
const CACHE_NAME = `app-cache-v${APP_VERSION}`;

// Repo kökündeki temel dosyalar (eksik dosya olursa kurulum patlamaz)
const CORE_ASSETS = [
  "./",
  "./index.html",
  "./manifest.json",
  "./questions_data.js"
];

self.addEventListener("install", (event) => {
  event.waitUntil(
    caches.open(CACHE_NAME).then((cache) =>
      Promise.all(
        CORE_ASSETS.map((url) =>
          cache.add(new Request(url, { cache: "reload" })).catch(() => {
            // İsteğe bağlı/henüz eklenmemiş dosya varsa kurulumu durdurma
          })
        )
      )
    )
  );
});

self.addEventListener("activate", (event) => {
  event.waitUntil(
    caches.keys()
      .then((keys) =>
        Promise.all(
          keys
            .filter((key) => key !== CACHE_NAME)
            .map((key) => caches.delete(key))
        )
      )
      .then(() => self.clients.claim())
  );
});

// index.html içindeki "Güncelle" butonuna basınca yeni SW hemen devreye girer
self.addEventListener("message", (event) => {
  if (event.data && event.data.type === "SKIP_WAITING") {
    self.skipWaiting();
  }
});

self.addEventListener("fetch", (event) => {
  const { request } = event;

  // Sadece GET isteklerini işle
  if (request.method !== "GET") return;

  const url = new URL(request.url);

  // Firebase Auth, Firestore, CDN ve harici istekleri SW'ye sokma (Google giriş bozulmasın)
  if (url.origin !== self.location.origin) return;

  // Sürüm kontrol dosyalarını ASLA cache'leme; hep doğrudan ağdan gelsin
  if (
    url.pathname.endsWith("/version.js") ||
    url.pathname.endsWith("/version.json")
  ) {
    return;
  }

  // Sayfa açılış/yenileme istekleri: Önce ağ, internet yoksa cache
  if (request.mode === "navigate") {
    event.respondWith(
      fetch(request)
        .then((response) => {
          if (response && response.ok && response.type === "basic") {
            const copy = response.clone();
            caches.open(CACHE_NAME).then((cache) => cache.put("./index.html", copy));
          }
          return response;
        })
        .catch(() =>
          caches.match(request, { ignoreSearch: true })
            .then((cached) => cached || caches.match("./index.html"))
        )
    );
    return;
  }

  // Diğer aynı-domain dosyalar: Önce ağ, internet yoksa cache
  event.respondWith(
    fetch(request)
      .then((response) => {
        if (response && response.ok && response.type === "basic") {
          const copy = response.clone();
          caches.open(CACHE_NAME).then((cache) => cache.put(request, copy));
        }
        return response;
      })
      .catch(() => caches.match(request))
  );
});
