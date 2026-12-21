# Sınıf AI Quiz — Saf Rust (`eframe` / `egui`)

`index.html` içindeki tüm mantık, tasarım ve **2.000 soruluk gömülü müfredat** HTML/JS olmadan doğrudan native Rust olarak portlanmıştır.

## Klasör Yapısı
- `Cargo.toml` — `eframe 0.29`, `serde`, `serde_json`, `rand 0.8`, `ureq 2`, `image 0.25`
- `data/mufredat_sorulari.json` — `include_str!` ile binary içine gömülü 2.000 soru
- `src/main.rs` — pencere ve uygulama başlatıcı
- `src/models.rs` — profil, soru, rozetler, sıralama ve görünüm durumları
- `src/elo.rs` — CEFR seviyeleri, FACEIT Lv 1–10 aralıkları ve %25 tabanlı sert Elo hesabı
- `src/storage.rs` — işletim sistemi veri klasörü kayıtları (`profile.json`, `user_questions.json`, `custom_base.json`, `leaderboard_cache.json`) ve güvenli env/config yükleme
- `src/firebase.rs` — arka plan thread (`std::thread` + `mpsc`) üzerinden Firestore REST + anonim auth + `version.json` kontrolü
- `src/ui.rs` — 4 ekran (`Quiz`, `Settings`, `Menu`, `Leaderboard`), modallar, özel çizimli FACEIT yayı, sistem Türkçe font yükleyici

## Çalıştırma & Derleme

### Windows / Pardus ETAP (Doğrudan Native)
```bash
cargo run --release
```
Pardus (Debian) üzerinde ilk derlemede eksik X11/OpenGL geliştirme paketleri istenirse:
```bash
sudo apt install build-essential pkg-config libxkbcommon-dev libxcb-shape0-dev libxcb-xfixes0-dev libgtk-3-dev
```

## Firebase API Anahtarını Güvenli Tanımlama
API anahtarı kaynak koduna **gömülü değildir**. Canlı sıralama tablosu için iki yoldan birini kullan:

1. **Ortam değişkeni:**
   - Windows PowerShell: `$env:FIREBASE_API_KEY="BURAYA_ANAHTAR"`
   - Pardus/Linux: `export FIREBASE_API_KEY="BURAYA_ANAHTAR"`
2. **Yerel dosya (`.gitignore` içinde):**
   Proje kökünde `firebase_config.json` oluştur:
   ```json
   {
     "api_key": "1:712061929508:android:4a3c59c11300c67c7df0b1",
     "project_id": "sinif-ai",
     "collection": "leaderboard",
     "version_url": "https://raw.githubusercontent.com/opziniO/sinif-ai-phoenix/main/version.json"
   }
   ```
Anahtar yoksa uygulama hatasız şekilde **çevrimdışı önizleme** modunda çalışır.

## Opsiyonel Görseller
`assets/bg_anitkabir.png` ve `assets/badges/1.png–7.png` dosyalarını koyarsan otomatik yüklenir. Dosyalar yoksa yerleşik vektör çizim yedekleri devreye girer.

## `sinif-ai-phoenix` ile Birleştirme Notu
Mevcut `sinif-ai-phoenix` `Cargo.toml` dosyanda daha yeni bir `eframe` sürümü (ör. `0.31+`) varsa:
- `Rounding::same(x)` → `CornerRadius::same(x as u8)`
- `Frame::none()` → `Frame::NONE`
- `Margin::symmetric(x, y)` → `Margin::symmetric(x as i8, y as i8)`
dönüşümlerini yapman yeterlidir.
