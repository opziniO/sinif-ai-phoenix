// ============================================================
// version.js — Sürüm ve Güncelleme Kontrol Dosyası
// Her yeni güncellemede SADECE APP_VERSION değerini artır
// (örnek: "1.0.1" -> "1.0.2") ve sw.js ile aynı tut.
// ============================================================

const APP_VERSION = "1.0.1";
const APP_UPDATED_AT = "2026-12-20";
const APP_NOTES = "iPhone PWA desteği, doğum tarihi girişi, Google giriş ve güncelleme kontrolü.";

// Hem tarayıcı (index.html) hem Service Worker ortamında güvenle çalışır
(function (global) {
  global.APP_VERSION = APP_VERSION;
  global.APP_UPDATED_AT = APP_UPDATED_AT;
  global.APP_NOTES = APP_NOTES;
  global.APP_VERSION_INFO = {
    version: APP_VERSION,
    updatedAt: APP_UPDATED_AT,
    notes: APP_NOTES
  };
})(typeof window !== "undefined" ? window : self);
