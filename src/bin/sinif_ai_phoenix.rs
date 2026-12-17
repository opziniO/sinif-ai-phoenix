use std::collections::{HashMap, VecDeque};
use std::ffi::{c_char, c_void, CString};
use std::fs;
use std::io::BufReader;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use chrono::{Datelike, Local, Timelike};
use eframe::egui::{
    self, Align2, Color32, ColorImage, FontData, FontDefinitions, FontFamily, FontId, Frame,
    Margin, Pos2, Rect, RichText, Rounding, Sense, Stroke, TextureHandle, TextureOptions, Vec2,
    ViewportBuilder, ViewportCommand, ViewportId,
};
use serde::{Deserialize, Serialize};

const MAX_W: usize = 640;
const MAX_H: usize = 480;
const GRAY_W: usize = 160;
const GRAY_H: usize = 120;
const MAX_FACES: usize = 50;
const GUNLER: [&str; 7] = [
    "Pazartesi", "Salı", "Çarşamba", "Perşembe", "Cuma", "Cumartesi", "Pazar",
];

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct YuFace {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    re_x: f32,
    re_y: f32,
    le_x: f32,
    le_y: f32,
    nose_x: f32,
    nose_y: f32,
    rm_x: f32,
    rm_y: f32,
    lm_x: f32,
    lm_y: f32,
    score: f32,
}

extern "C" {
    fn vb_list_cameras(out_indices: *mut i32, max_count: i32) -> i32;
    fn vb_create_detector(
        model_path: *const c_char,
        score_thresh: f32,
        nms_thresh: f32,
        top_k: i32,
    ) -> *mut c_void;
    fn vb_destroy_detector(det: *mut c_void);
    fn vb_open_camera(index: i32, width: i32, height: i32) -> *mut c_void;
    fn vb_close_camera(cam: *mut c_void);
    fn vb_read_and_detect(
        cam: *mut c_void,
        det: *mut c_void,
        out_rgb: *mut u8,
        max_w: i32,
        max_h: i32,
        out_w: *mut i32,
        out_h: *mut i32,
        out_gray_small: *mut u8,
        gray_w: i32,
        gray_h: i32,
        out_faces: *mut YuFace,
        max_faces: i32,
    ) -> i32;
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Ders {
    no: String,
    ad: String,
    ders_adi: String,
    baslangic: String,
    bitis: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct ZilProgrami {
    sinif_bilgisi: String,
    okul_baslangic: String,
    okul_cikis: String,
    ders_bitince_bos_kapat: bool,
    bos_sinif_bekleme_sn: u64,
    gunluk_program: HashMap<String, Vec<Ders>>,
}

impl Default for ZilProgrami {
    fn default() -> Self {
        let mut gp = HashMap::new();
        gp.insert(
            "Pazartesi".to_string(),
            vec![
                d("01", "1. Ders", "T.C. İnkılap Tarihi ve Atatürkçülük", "08:15", "08:55"),
                d("02", "2. Ders", "T.C. İnkılap Tarihi ve Atatürkçülük", "09:05", "09:45"),
                d("03", "3. Ders", "İngilizce", "09:55", "10:35"),
                d("04", "4. Ders", "İngilizce", "10:45", "11:25"),
                d("05", "5. Ders", "Seçmeli Hed. Tem. Eğ. Matematik", "11:35", "12:15"),
                d("06", "6. Ders", "Seçmeli Birinci Yabancı Dil (İngilizce)", "13:30", "14:10"),
                d("07", "7. Ders", "Seçmeli Birinci Yabancı Dil (İngilizce)", "14:20", "15:00"),
                d("08", "8. Ders", "Seçmeli Birinci Yabancı Dil (İngilizce)", "15:10", "15:50"),
            ],
        );
        gp.insert(
            "Salı".to_string(),
            vec![
                d("01", "1. Ders", "Din Kültürü ve Ahlak Bilgisi", "08:15", "08:55"),
                d("02", "2. Ders", "Din Kültürü ve Ahlak Bilgisi", "09:05", "09:45"),
                d("03", "3. Ders", "Seçmeli Hed. Tem. Eğ. Edebiyat", "09:55", "10:35"),
                d("04", "4. Ders", "Seçmeli Hed. Tem. Eğ. Edebiyat", "10:45", "11:25"),
                d("05", "5. Ders", "Seçmeli Türk Dili ve Edebiyatı", "11:35", "12:15"),
                d("06", "6. Ders", "Seçmeli Birinci Yabancı Dil (İngilizce)", "13:30", "14:10"),
                d("07", "7. Ders", "Seçmeli Birinci Yabancı Dil (İngilizce)", "14:20", "15:00"),
                d("08", "8. Ders", "Seçmeli Birinci Yabancı Dil (İngilizce)", "15:10", "15:50"),
            ],
        );
        gp.insert(
            "Çarşamba".to_string(),
            vec![
                d("01", "1. Ders", "Seçmeli Türk Dili ve Edebiyatı", "08:15", "08:55"),
                d("02", "2. Ders", "Seçmeli Türk Dili ve Edebiyatı", "09:05", "09:45"),
                d("03", "3. Ders", "Seçmeli Hed. Tem. Eğ. Matematik", "09:55", "10:35"),
                d("04", "4. Ders", "Seçmeli Hed. Tem. Eğ. Matematik", "10:45", "11:25"),
                d("05", "5. Ders", "Seçmeli Klasik Ahlak Metinleri", "11:35", "12:15"),
                d("06", "6. Ders", "Görsel Sanatlar", "13:30", "14:10"),
                d("07", "7. Ders", "Türk Dili ve Edebiyatı", "14:20", "15:00"),
                d("08", "8. Ders", "Türk Dili ve Edebiyatı", "15:10", "15:50"),
            ],
        );
        gp.insert(
            "Perşembe".to_string(),
            vec![
                d("01", "1. Ders", "Türk Dili ve Edebiyatı", "08:15", "08:55"),
                d("02", "2. Ders", "Seçmeli Birinci Yabancı Dil (İngilizce)", "09:05", "09:45"),
                d("03", "3. Ders", "Seçmeli Birinci Yabancı Dil (İngilizce)", "09:55", "10:35"),
                d("04", "4. Ders", "Seçmeli Birinci Yabancı Dil (İngilizce)", "10:45", "11:25"),
                d("05", "5. Ders", "Rehberlik ve Yönlendirme", "11:35", "12:15"),
                d("06", "6. Ders", "Görsel Sanatlar", "13:30", "14:10"),
                d("07", "7. Ders", "Seçmeli Klasik Ahlak Metinleri", "14:20", "15:00"),
                d("08", "8. Ders", "Seçmeli Birinci Yabancı Dil (İngilizce)", "15:10", "15:50"),
            ],
        );
        gp.insert(
            "Cuma".to_string(),
            vec![
                d("01", "1. Ders", "İngilizce", "08:15", "08:55"),
                d("02", "2. Ders", "İngilizce", "09:05", "09:45"),
                d("03", "3. Ders", "Seçmeli Proje Tasarımı ve Uygulamaları", "09:55", "10:35"),
                d("04", "4. Ders", "Seçmeli Proje Tasarımı ve Uygulamaları", "10:45", "11:25"),
                d("05", "5. Ders", "Seçmeli Birinci Yabancı Dil (İngilizce)", "11:35", "12:15"),
                d("06", "6. Ders", "Seçmeli Birinci Yabancı Dil (İngilizce)", "13:30", "14:10"),
                d("07", "7. Ders", "Türk Dili ve Edebiyatı", "14:20", "15:00"),
                d("08", "8. Ders", "Türk Dili ve Edebiyatı", "15:10", "15:50"),
            ],
        );
        Self {
            sinif_bilgisi: "12/A (Yabancı Dil Alanı)".to_string(),
            okul_baslangic: "08:15".to_string(),
            okul_cikis: "15:50".to_string(),
            ders_bitince_bos_kapat: false,
            bos_sinif_bekleme_sn: 180,
            gunluk_program: gp,
        }
    }
}

fn d(no: &str, ad: &str, ders_adi: &str, bas: &str, bit: &str) -> Ders {
    Ders {
        no: no.to_string(),
        ad: ad.to_string(),
        ders_adi: ders_adi.to_string(),
        baslangic: bas.to_string(),
        bitis: bit.to_string(),
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct BosSinifRef {
    gray: Vec<u8>,
    sahte_noktalar: Vec<[f32; 2]>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct EgitimOrnek {
    ozellik: [f32; 4],
    etiket: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct KayitOzet {
    tarih: String,
    gun: String,
    tur: String,
    ders: String,
    ort_kisi: f32,
    max_kisi: usize,
    ort_dinleyen: f32,
    olcum_dk: f32,
    dinlenen_dk: f32,
    ogrenci_dk: f32,
    puan_100: f32,
    puan_500: f32,
    dosya: String,
}

#[derive(Clone, Debug)]
struct KutuEtiket {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    etiket: String,
    renk: Color32,
}

struct SharedFrame {
    seq: u64,
    rgb: Vec<u8>,
    w: usize,
    h: usize,
    cam_ok: bool,
    cam_index: i32,
    available_cams: Vec<i32>,
    model_yuklu: bool,
    kutular: Vec<KutuEtiket>,
    kisi_sayisi: usize,
    dinleyen: usize,
    kitap: usize,
    daginik: usize,
    uyuyan: usize,
    anlik_puan: f32,
    son_egitim_mesaj: String,
}

impl Default for SharedFrame {
    fn default() -> Self {
        Self {
            seq: 0,
            rgb: Vec::new(),
            w: 0,
            h: 0,
            cam_ok: false,
            cam_index: 0,
            available_cams: Vec::new(),
            model_yuklu: false,
            kutular: Vec::new(),
            kisi_sayisi: 0,
            dinleyen: 0,
            kitap: 0,
            daginik: 0,
            uyuyan: 0,
            anlik_puan: 0.0,
            son_egitim_mesaj: String::new(),
        }
    }
}

struct WorkerCmd {
    target_fps: u32,
    selected_cam: i32,
    puan_aktif: bool,
    capture_empty_ref: bool,
    train_label: Option<String>,
    reset_model: bool,
}

#[derive(Default)]
struct OturumIstatistik {
    ornek_sayisi: u64,
    toplam_sn: f64,
    dinlenen_sn: f64,
    tahta_sn: f64,
    kitap_sn: f64,
    ogrenci_dk_toplam: f64,
    kisi_toplam: u64,
    max_kisi: usize,
    dinleyen_toplam: u64,
    puan_toplam: f64,
}

impl OturumIstatistik {
    fn ekle(&mut self, dt: f64, kisi: usize, tahta: usize, kitap: usize, puan: f32) {
        if kisi == 0 {
            return;
        }
        let d_top = tahta + kitap;
        let f_kisi = kisi as f64;
        self.ornek_sayisi += 1;
        self.toplam_sn += dt;
        self.dinlenen_sn += dt * (d_top as f64 / f_kisi);
        self.tahta_sn += dt * (tahta as f64 / f_kisi);
        self.kitap_sn += dt * (kitap as f64 / f_kisi);
        self.ogrenci_dk_toplam += (d_top as f64) * (dt / 60.0);
        self.kisi_toplam += kisi as u64;
        if kisi > self.max_kisi {
            self.max_kisi = kisi;
        }
        self.dinleyen_toplam += d_top as u64;
        self.puan_toplam += puan as f64;
    }

    fn sifirla(&mut self) {
        *self = Self::default();
    }
}

fn app_base_dir() -> PathBuf {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(p) = exe.parent() {
            return p.to_path_buf();
        }
    }
    std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}

fn slugify(s: &str) -> String {
    let mut out = String::new();
    for ch in s.chars() {
        let m = match ch {
            'ç' | 'Ç' => 'c',
            'ğ' | 'Ğ' => 'g',
            'ı' | 'İ' => 'i',
            'ö' | 'Ö' => 'o',
            'ş' | 'Ş' => 's',
            'ü' | 'Ü' => 'u',
            c if c.is_ascii_alphanumeric() => c,
            _ => '_',
        };
        if m == '_' && out.ends_with('_') {
            continue;
        }
        out.push(m);
    }
    out.trim_matches('_').to_string()
}

fn ozellik_cikar(f: &YuFace) -> [f32; 4] {
    let goz_mesafe = (f.le_x - f.re_x).abs().max(1e-4);
    let goz_orta_x = (f.re_x + f.le_x) * 0.5;
    let yatay = 0.5 + (f.nose_x - goz_orta_x) / (goz_mesafe * 2.0);
    let goz_orta_y = (f.re_y + f.le_y) * 0.5;
    let agiz_orta_y = (f.rm_y + f.lm_y) * 0.5;
    let dikey_mesafe = (agiz_orta_y - goz_orta_y).abs().max(1e-4);
    let dikey = (f.nose_y - goz_orta_y) / dikey_mesafe;
    let egim = (f.le_y - f.re_y).abs() / goz_mesafe;
    let oran = f.h / f.w.max(1e-4);
    [yatay, dikey, egim, oran]
}

fn siniflandir(ozellik: [f32; 4], ornekler: &[EgitimOrnek]) -> (&'static str, &'static str, f32, Color32) {
    let sinif_kodu = if ornekler.len() >= 4 {
        let mut mesafeler: Vec<(f32, &str)> = ornekler
            .iter()
            .map(|o| {
                let dx = o.ozellik[0] - ozellik[0];
                let dy = o.ozellik[1] - ozellik[1];
                let de = o.ozellik[2] - ozellik[2];
                let dr = (o.ozellik[3] - ozellik[3]) * 0.4;
                ((dx * dx + dy * dy + de * de + dr * dr).sqrt(), o.etiket.as_str())
            })
            .collect();
        mesafeler.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
        let k = mesafeler.len().min(5);
        let mut oy: HashMap<&str, f32> = HashMap::new();
        for (dist, lbl) in &mesafeler[..k] {
            *oy.entry(*lbl).or_insert(0.0) += 1.0 / (dist + 0.02);
        }
        oy.into_iter()
            .max_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal))
            .map(|(lbl, _)| lbl)
            .unwrap_or("DINLIYOR")
    } else {
        let yatay = ozellik[0];
        let dikey = ozellik[1];
        let egim = ozellik[2];
        if dikey > 0.92 || egim > 0.42 {
            "UYUYOR"
        } else if yatay < 0.30 || yatay > 0.70 || dikey < 0.32 {
            "DAGINIK"
        } else if dikey > 0.72 {
            "KITAP_NOT"
        } else {
            "DINLIYOR"
        }
    };

    match sinif_kodu {
        "UYUYOR" => ("UYUYOR", "Uyuyor", 10.0, Color32::from_rgb(205, 55, 55)),
        "DAGINIK" => ("DAGINIK", "Dağınık", 30.0, Color32::from_rgb(245, 165, 35)),
        "KITAP_NOT" => ("KITAP_NOT", "Kitap/Not", 85.0, Color32::from_rgb(56, 189, 248)),
        _ => ("DINLIYOR", "Dinliyor", 100.0, Color32::from_rgb(0, 200, 83)),
    }
}

fn cal_ses_dosyasi(base: &Path, anahtar: &str) {
    let klasorler = [base.join("assets/sounds"), base.join("assets"), base.to_path_buf()];
    let mut hedef_yol: Option<PathBuf> = None;
    'dis: for k in &klasorler {
        if let Ok(rd) = fs::read_dir(k) {
            for ent in rd.flatten() {
                let p = ent.path();
                if let Some(ad) = p.file_name().and_then(|s| s.to_str()) {
                    let low = ad.to_lowercase();
                    if (low.ends_with(".mp3") || low.ends_with(".wav")) && low.contains(anahtar) {
                        hedef_yol = Some(p);
                        break 'dis;
                    }
                }
            }
        }
    }
    if let Some(yol) = hedef_yol {
        thread::spawn(move || {
            if let Ok((_stream, handle)) = rodio::OutputStream::try_default() {
                if let Ok(file) = fs::File::open(&yol) {
                    if let Ok(src) = rodio::Decoder::new(BufReader::new(file)) {
                        if let Ok(sink) = rodio::Sink::try_new(&handle) {
                            sink.append(src);
                            sink.sleep_until_end();
                        }
                    }
                }
            }
        });
    }
}

fn yukle_gorsel(base: &Path, adaylar: &[&str]) -> Option<ColorImage> {
    for rel in adaylar {
        let p = base.join(rel);
        if p.exists() {
            if let Ok(img) = image::open(&p) {
                let rgba = img.to_rgba8();
                let size = [rgba.width() as usize, rgba.height() as usize];
                return Some(ColorImage::from_rgba_unmultiplied(size, rgba.as_raw()));
            }
        }
    }
    None
}

fn yukle_turkce_font(ctx: &egui::Context) {
    let adaylar = [
        "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
        "/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf",
    ];
    for yol in adaylar {
        if let Ok(veri) = fs::read(yol) {
            let mut fonts = FontDefinitions::default();
            fonts
                .font_data
                .insert("tr_sans".to_owned(), FontData::from_owned(veri));
            fonts
                .families
                .entry(FontFamily::Proportional)
                .or_default()
                .insert(0, "tr_sans".to_owned());
            ctx.set_fonts(fonts);
            return;
        }
    }
}

fn masautu_kisayol_bagla(rapor_dir: &Path) {
    if let Ok(home) = std::env::var("HOME") {
        let desk = PathBuf::from(&home).join("Masaüstü");
        if desk.exists() {
            let link = desk.join("Ders_Katilim_Raporlari");
            if !link.exists() {
                let _ = std::os::unix::fs::symlink(rapor_dir, link);
            }
        }
    }
}

fn rapor_kaydet(
    base: &Path,
    sinif_bilgisi: &str,
    tur: &str,
    ders_adi: &str,
    ders_no: &str,
    saat_araligi: &str,
    ist: &OturumIstatistik,
) -> Option<KayitOzet> {
    if ist.ornek_sayisi == 0 {
        return None;
    }
    let rapor_dir = base.join("ders_raporlari");
    let _ = fs::create_dir_all(&rapor_dir);
    masautu_kisayol_bagla(&rapor_dir);

    let now = Local::now();
    let tarih_iso = now.format("%Y-%m-%d").to_string();
    let tarih_tr = now.format("%d.%m.%Y %H:%M").to_string();
    let gun = GUNLER[now.weekday().num_days_from_monday() as usize];

    let ort_kisi = ist.kisi_toplam as f32 / ist.ornek_sayisi as f32;
    let ort_dinleyen = ist.dinleyen_toplam as f32 / ist.ornek_sayisi as f32;
    let olcum_dk = (ist.toplam_sn / 60.0) as f32;
    let dinlenen_dk = (ist.dinlenen_sn / 60.0) as f32;
    let tahta_dk = (ist.tahta_sn / 60.0) as f32;
    let kitap_dk = (ist.kitap_sn / 60.0) as f32;
    let puan_100 = (ist.puan_toplam / ist.ornek_sayisi as f64) as f32;
    let puan_500 = puan_100 * 5.0;
    let aktif_yuzde = if olcum_dk > 0.001 {
        (dinlenen_dk / olcum_dk) * 100.0
    } else {
        0.0
    };

    let yorum = if puan_100 >= 85.0 {
        "Mükemmel katılım: Sınıf yüksek odakla dersi takip etti."
    } else if puan_100 >= 65.0 {
        "İyi katılım: Genel odak olumlu, kısa dikkat dağılmaları gözlendi."
    } else {
        "Geliştirilmeli: Dikkati toplamak için etkileşim artırılabilir."
    };

    let dosya_adi = format!(
        "{}_{}_{}_{}_{}.txt",
        tarih_iso,
        slugify(gun),
        ders_no,
        slugify(tur),
        slugify(ders_adi)
    );
    let yol = rapor_dir.join(&dosya_adi);

    let metin = format!(
        "============================================================\n\
         SINIF AI V3.12 PHOENIX - KATILIM RAPORU ({})\n\
         ============================================================\n\
         Sınıf / Alan                 : {}\n\
         Tarih / Gün                  : {} ({})\n\
         Ders                         : {} ({})\n\
         ------------------------------------------------------------\n\
         Ortalama Öğrenci Sayısı      : {:.1} kişi (En yüksek: {} kişi)\n\
         Aktif Dinleyen (Ortalama)    : {:.1} öğrenci (%{:.1})\n\
         Toplam Ölçüm Süresi          : {:.1} dakika\n\
         Toplam Dinlenilen Süre       : {:.1} dakika\n\
           - Tahtaya Odaklı Dinleme   : {:.1} dakika\n\
           - Kitap / Defter Çalışma   : {:.1} dakika\n\
         Toplam Öğrenci-Dakika        : {:.1} öğrenci-dakika\n\
         ------------------------------------------------------------\n\
         100 Üzerinden Puan           : {:.1} / 100\n\
         500 Üzerinden Puan           : {:.1} / 500\n\
         ------------------------------------------------------------\n\
         Değerlendirme: {}\n\
         Gizlilik Notu: Görüntü kaydedilmeden RAM üzerinde işlendi.\n\
         ============================================================\n",
        tur,
        sinif_bilgisi,
        tarih_tr,
        gun,
        ders_adi,
        saat_araligi,
        ort_kisi,
        ist.max_kisi,
        ort_dinleyen,
        aktif_yuzde,
        olcum_dk,
        dinlenen_dk,
        tahta_dk,
        kitap_dk,
        ist.ogrenci_dk_toplam,
        puan_100,
        puan_500,
        yorum
    );

    let _ = fs::write(&yol, metin);
    let ozet = KayitOzet {
        tarih: tarih_tr,
        gun: gun.to_string(),
        tur: tur.to_string(),
        ders: ders_adi.to_string(),
        ort_kisi: (ort_kisi * 10.0).round() / 10.0,
        max_kisi: ist.max_kisi,
        ort_dinleyen: (ort_dinleyen * 10.0).round() / 10.0,
        olcum_dk: (olcum_dk * 10.0).round() / 10.0,
        dinlenen_dk: (dinlenen_dk * 10.0).round() / 10.0,
        ogrenci_dk: (ist.ogrenci_dk_toplam as f32 * 10.0).round() / 10.0,
        puan_100: (puan_100 * 10.0).round() / 10.0,
        puan_500: (puan_500 * 10.0).round() / 10.0,
        dosya: yol.to_string_lossy().to_string(),
    };

    let gecmis_yol = base.join("gecmis_kayitlar.json");
    let mut liste: Vec<KayitOzet> = fs::read_to_string(&gecmis_yol)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    liste.insert(0, ozet.clone());
    if liste.len() > 200 {
        liste.truncate(200);
    }
    if let Ok(j) = serde_json::to_string_pretty(&liste) {
        let _ = fs::write(&gecmis_yol, j);
    }
    Some(ozet)
}

fn ciz_yay(
    painter: &egui::Painter,
    center: Pos2,
    r: f32,
    bas_aci: f32,
    bit_aci: f32,
    kalinlik: f32,
    renk: Color32,
) {
    if (bit_aci - bas_aci).abs() < 0.01 {
        return;
    }
    let adim = ((bit_aci - bas_aci).abs() * 24.0).ceil().max(4.0) as usize;
    let mut pts = Vec::with_capacity(adim + 1);
    for i in 0..=adim {
        let t = i as f32 / adim as f32;
        let a = bas_aci + (bit_aci - bas_aci) * t;
        pts.push(egui::pos2(center.x + r * a.cos(), center.y + r * a.sin()));
    }
    painter.add(egui::epaint::PathShape::line(pts, Stroke::new(kalinlik, renk)));
}

fn tahtayi_kapat() {
    let _ = Command::new("sh")
        .arg("-c")
        .arg("dbus-send --system --print-reply --dest=org.freedesktop.login1 /org/freedesktop/login1 org.freedesktop.login1.Manager.PowerOff boolean:true || systemctl poweroff -i || pkexec systemctl poweroff || xfce4-session-logout --halt --fast")
        .spawn();
}

struct PhoenixApp {
    base: PathBuf,
    shared: Arc<Mutex<SharedFrame>>,
    cmd: Arc<Mutex<WorkerCmd>>,
    stop_flag: Arc<AtomicBool>,
    cam_tex: Option<TextureHandle>,
    last_seq: u64,
    wakey_tex: Option<TextureHandle>,
    kamera_gizli: bool,
    puan_aktif: bool,
    target_fps: u32,
    zil: ZilProgrami,
    oturum_ist: OturumIstatistik,
    ders_ist: OturumIstatistik,
    raporlanan_dersler: Vec<String>,
    son_tik: Instant,
    dinleme_pencere: VecDeque<f32>,
    uyari_acik: bool,
    uyari_bekleme: bool,
    son_uyari: Option<Instant>,
    bos_baslangic: Option<Instant>,
    kapanis_modal: bool,
    kapanis_baslangic: Option<Instant>,
    kapanis_iptal_son: Option<Instant>,
    ai_egitim_menu: bool,
    gecmis_modal: bool,
    gecmis_liste: Vec<KayitOzet>,
    talimat_modal: bool,
    guncelleme_modal: bool,
    toast: Option<(String, Instant)>,
}

impl PhoenixApp {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        yukle_turkce_font(&cc.egui_ctx);
        let base = app_base_dir();

        let zil_yol = base.join("zil_programi.json");
        let zil: ZilProgrami = if let Ok(s) = fs::read_to_string(&zil_yol) {
            serde_json::from_str(&s).unwrap_or_default()
        } else {
            let vars = ZilProgrami::default();
            if let Ok(j) = serde_json::to_string_pretty(&vars) {
                let _ = fs::write(&zil_yol, j);
            }
            vars
        };

        let gecmis_liste: Vec<KayitOzet> = fs::read_to_string(base.join("gecmis_kayitlar.json"))
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();

        let wakey_tex = yukle_gorsel(&base, &["assets/wakey.png", "assets/wakey.jpg"])
            .map(|img| cc.egui_ctx.load_texture("wakey_img", img, TextureOptions::LINEAR));

        let shared = Arc::new(Mutex::new(SharedFrame::default()));
        let cmd = Arc::new(Mutex::new(WorkerCmd {
            target_fps: 24,
            selected_cam: -1,
            puan_aktif: true,
            capture_empty_ref: false,
            train_label: None,
            reset_model: false,
        }));
        let stop_flag = Arc::new(AtomicBool::new(false));

        let s_clone = Arc::clone(&shared);
        let c_clone = Arc::clone(&cmd);
        let st_clone = Arc::clone(&stop_flag);
        let base_clone = base.clone();
        thread::spawn(move || kamera_is_parcacigi(base_clone, s_clone, c_clone, st_clone));

        Self {
            base,
            shared,
            cmd,
            stop_flag,
            cam_tex: None,
            last_seq: 0,
            wakey_tex,
            kamera_gizli: false,
            puan_aktif: true,
            target_fps: 24,
            zil,
            oturum_ist: OturumIstatistik::default(),
            ders_ist: OturumIstatistik::default(),
            raporlanan_dersler: Vec::new(),
            son_tik: Instant::now(),
            dinleme_pencere: VecDeque::with_capacity(20),
            uyari_acik: false,
            uyari_bekleme: false,
            son_uyari: None,
            bos_baslangic: None,
            kapanis_modal: false,
            kapanis_baslangic: None,
            kapanis_iptal_son: None,
            ai_egitim_menu: false,
            gecmis_modal: false,
            gecmis_liste,
            talimat_modal: false,
            guncelleme_modal: false,
            toast: None,
        }
    }

    fn aktif_ders(&self) -> (String, Option<Ders>) {
        let now = Local::now();
        let gun = GUNLER[now.weekday().num_days_from_monday() as usize].to_string();
        let saat_dk = format!("{:02}:{:02}", now.hour(), now.minute());
        let found = self
            .zil
            .gunluk_program
            .get(&gun)
            .and_then(|liste| {
                liste
                    .iter()
                    .find(|d| d.baslangic <= saat_dk && saat_dk < d.bitis)
                    .cloned()
            });
        (gun, found)
    }

    fn toast_goster(&mut self, msg: impl Into<String>) {
        self.toast = Some((msg.into(), Instant::now()));
    }

    fn bildirim_penceresi_ciz(&mut self, ctx: &egui::Context) {
        if !self.uyari_acik {
            return;
        }
        let mon = ctx
            .input(|i| i.viewport().monitor_size)
            .unwrap_or(Vec2::new(1280.0, 720.0));
        let pop_w = 430.0f32;
        let pop_h = 220.0f32;
        let pos_x = (mon.x - pop_w - 24.0).max(20.0);
        let pos_y = (mon.y - pop_h - 60.0).max(20.0);

        let builder = ViewportBuilder::default()
            .with_title("Sınıf AI V3.12 Phoenix — Uyarı")
            .with_inner_size([pop_w, pop_h])
            .with_position([pos_x, pos_y])
            .with_decorations(false)
            .with_always_on_top()
            .with_resizable(false);

        let mut kapat = false;
        ctx.show_viewport_immediate(ViewportId::from_hash_of("wakey_alert"), builder, |pctx, _| {
            if pctx.input(|i| i.viewport().close_requested()) {
                kapat = true;
            }
            egui::CentralPanel::default()
                .frame(Frame::none().fill(Color32::WHITE))
                .show(pctx, |ui| {
                    let full = ui.max_rect();
                    let header_h = 46.0;
                    let header = Rect::from_min_size(full.min, Vec2::new(full.width(), header_h));
                    let p = ui.painter().clone();
                    p.rect_filled(header, Rounding::ZERO, Color32::from_rgb(172, 172, 172));

                    let tx = header.min.x + 26.0;
                    let ty = header.center().y;
                    p.convex_polygon(
                        vec![
                            egui::pos2(tx, ty - 13.0),
                            egui::pos2(tx - 14.0, ty + 11.0),
                            egui::pos2(tx + 14.0, ty + 11.0),
                        ],
                        Color32::from_rgb(255, 193, 7),
                        Stroke::new(1.5, Color32::from_rgb(210, 140, 0)),
                    );
                    p.text(
                        egui::pos2(tx, ty + 2.0),
                        Align2::CENTER_CENTER,
                        "!",
                        FontId::proportional(16.0),
                        Color32::BLACK,
                    );

                    p.text(
                        egui::pos2(header.min.x + 50.0, header.center().y),
                        Align2::LEFT_CENTER,
                        "Sınıf AI V3.12 Phoenix",
                        FontId::proportional(20.0),
                        Color32::BLACK,
                    );

                    let xc = egui::pos2(header.max.x - 24.0, header.center().y);
                    let xrect = Rect::from_center_size(xc, Vec2::splat(30.0));
                    p.circle_filled(xc, 15.0, Color32::from_rgb(245, 65, 65));
                    p.line_segment(
                        [egui::pos2(xc.x - 6.0, xc.y - 6.0), egui::pos2(xc.x + 6.0, xc.y + 6.0)],
                        Stroke::new(3.0, Color32::WHITE),
                    );
                    p.line_segment(
                        [egui::pos2(xc.x + 6.0, xc.y - 6.0), egui::pos2(xc.x - 6.0, xc.y + 6.0)],
                        Stroke::new(3.0, Color32::WHITE),
                    );
                    if ui.allocate_rect(xrect, Sense::click()).clicked() {
                        kapat = true;
                    }

                    let img_rect = Rect::from_min_size(
                        egui::pos2(full.min.x + 14.0, header.max.y + 14.0),
                        Vec2::new(146.0, full.height() - header_h - 28.0),
                    );
                    p.rect_filled(img_rect, Rounding::same(12.0), Color32::BLACK);
                    if let Some(tex) = &self.wakey_tex {
                        ui.put(
                            img_rect.shrink(3.0),
                            egui::Image::from_texture(tex).fit_to_exact_size(img_rect.shrink(3.0).size()),
                        );
                    } else {
                        p.text(
                            img_rect.center(),
                            Align2::CENTER_CENTER,
                            "Wakey\nwakey!",
                            FontId::proportional(22.0),
                            Color32::WHITE,
                        );
                    }

                    let txt_rect = Rect::from_min_max(
                        egui::pos2(img_rect.max.x + 16.0, header.max.y + 38.0),
                        egui::pos2(full.max.x - 16.0, full.max.y - 20.0),
                    );
                    ui.put(
                        txt_rect,
                        egui::Label::new(
                            RichText::new("Ders dinleme oranı\n%45'in altına düştü!")
                                .size(22.0)
                                .color(Color32::BLACK)
                                .strong(),
                        )
                        .wrap(true),
                    );
                });
        });

        if kapat {
            self.uyari_acik = false;
        }
    }
}

fn kamera_is_parcacigi(
    base: PathBuf,
    shared: Arc<Mutex<SharedFrame>>,
    cmd: Arc<Mutex<WorkerCmd>>,
    stop_flag: Arc<AtomicBool>,
) {
    let model_yol = base.join("face_detection_yunet_2023mar.onnx");
    let det_ptr: *mut c_void = if model_yol.exists() {
        if let Ok(cs) = CString::new(model_yol.to_string_lossy().as_bytes()) {
            unsafe { vb_create_detector(cs.as_ptr(), 0.50, 0.30, MAX_FACES as i32) }
        } else {
            std::ptr::null_mut()
        }
    } else {
        std::ptr::null_mut()
    };

    let mut bos_ref: Option<BosSinifRef> = fs::read_to_string(base.join("bos_sinif_ref.json"))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok());
    let mut ornekler: Vec<EgitimOrnek> = fs::read_to_string(base.join("sinif_egitim_acilar.json"))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();

    let mut cam_ptr: *mut c_void = std::ptr::null_mut();
    let mut acik_cam_idx: i32 = -1;
    let mut last_scan = Instant::now() - Duration::from_secs(10);
    let mut avail_cams: Vec<i32> = Vec::new();
    let mut rgb_buf = vec![0u8; MAX_W * MAX_H * 3];
    let mut gray_buf = vec![0u8; GRAY_W * GRAY_H];
    let mut faces_buf = vec![YuFace::default(); MAX_FACES];
    let mut seq: u64 = 0;

    while !stop_flag.load(Ordering::Relaxed) {
        let (target_fps, req_cam, puan_aktif, cap_empty, train_lbl, reset_mdl) = {
            let mut c = cmd.lock().unwrap();
            let tr = c.train_label.take();
            let ce = c.capture_empty_ref;
            c.capture_empty_ref = false;
            let rm = c.reset_model;
            c.reset_model = false;
            (c.target_fps, c.selected_cam, c.puan_aktif, ce, tr, rm)
        };

        if reset_mdl {
            ornekler.clear();
            let _ = fs::remove_file(base.join("sinif_egitim_acilar.json"));
            if let Ok(mut s) = shared.lock() {
                s.son_egitim_mesaj = "AI eğitim verisi sıfırlandı.".to_string();
            }
        }

        if last_scan.elapsed() > Duration::from_secs(3) || avail_cams.is_empty() {
            let mut idxs = [0i32; 10];
            let cnt = unsafe { vb_list_cameras(idxs.as_mut_ptr(), 10) };
            avail_cams = idxs[..cnt.max(0) as usize].to_vec();
            last_scan = Instant::now();
        }

        let istenen = if req_cam >= 0 {
            req_cam
        } else if !avail_cams.is_empty() {
            avail_cams[0]
        } else {
            0
        };

        if cam_ptr.is_null() || acik_cam_idx != istenen {
            if !cam_ptr.is_null() {
                unsafe { vb_close_camera(cam_ptr) };
                cam_ptr = std::ptr::null_mut();
            }
            if !avail_cams.is_empty() {
                cam_ptr = unsafe { vb_open_camera(istenen, MAX_W as i32, MAX_H as i32) };
                acik_cam_idx = istenen;
            }
        }

        let mut out_w: i32 = 0;
        let mut out_h: i32 = 0;
        let n_raw = if !cam_ptr.is_null() {
            unsafe {
                vb_read_and_detect(
                    cam_ptr,
                    det_ptr,
                    rgb_buf.as_mut_ptr(),
                    MAX_W as i32,
                    MAX_H as i32,
                    &mut out_w,
                    &mut out_h,
                    gray_buf.as_mut_ptr(),
                    GRAY_W as i32,
                    GRAY_H as i32,
                    faces_buf.as_mut_ptr(),
                    MAX_FACES as i32,
                )
            }
        } else {
            -1
        };

        if n_raw < 0 {
            if !cam_ptr.is_null() {
                unsafe { vb_close_camera(cam_ptr) };
                cam_ptr = std::ptr::null_mut();
            }
            if let Ok(mut s) = shared.lock() {
                s.cam_ok = false;
                s.cam_index = istenen;
                s.available_cams = avail_cams.clone();
                s.model_yuklu = !det_ptr.is_null();
            }
            thread::sleep(Duration::from_millis(500));
            continue;
        }

        let w = out_w.max(1) as usize;
        let h = out_h.max(1) as usize;
        let ham_yuzler = &faces_buf[..n_raw.max(0) as usize];

        if cap_empty {
            let mut noktalar = Vec::new();
            for f in ham_yuzler {
                noktalar.push([
                    (f.x + f.w * 0.5) / w as f32,
                    (f.y + f.h * 0.5) / h as f32,
                ]);
            }
            let r = BosSinifRef {
                gray: gray_buf.clone(),
                sahte_noktalar: noktalar,
            };
            if let Ok(j) = serde_json::to_string(&r) {
                let _ = fs::write(base.join("bos_sinif_ref.json"), j);
            }
            let sayi = r.sahte_noktalar.len();
            bos_ref = Some(r);
            if let Ok(mut s) = shared.lock() {
                s.son_egitim_mesaj = format!("Boş sınıf kaydedildi ({} sabit nokta maskelendi).", sayi);
            }
        }

        let mut gecerli_yuzler = Vec::new();
        for f in ham_yuzler {
            let cx_n = (f.x + f.w * 0.5) / w as f32;
            let cy_n = (f.y + f.h * 0.5) / h as f32;
            let mut sahte = false;
            if let Some(ref br) = bos_ref {
                if br.gray.len() == GRAY_W * GRAY_H {
                    for &[sx, sy] in &br.sahte_noktalar {
                        if (cx_n - sx).abs() < 0.05 && (cy_n - sy).abs() < 0.06 {
                            let gx = (cx_n * GRAY_W as f32) as isize;
                            let gy = (cy_n * GRAY_H as f32) as isize;
                            let mut sum: u32 = 0;
                            let mut cnt: u32 = 0;
                            for yy in (gy - 4).max(0)..=(gy + 4).min(GRAY_H as isize - 1) {
                                for xx in (gx - 4).max(0)..=(gx + 4).min(GRAY_W as isize - 1) {
                                    let idx = (yy as usize) * GRAY_W + (xx as usize);
                                    sum += (br.gray[idx] as i32 - gray_buf[idx] as i32).unsigned_abs();
                                    cnt += 1;
                                }
                            }
                            if cnt > 0 && (sum / cnt) < 18 {
                                sahte = true;
                                break;
                            }
                        }
                    }
                }
            }
            if !sahte {
                gecerli_yuzler.push(*f);
            }
        }

        if let Some(lbl) = train_lbl {
            let eklenen = gecerli_yuzler.len();
            if eklenen > 0 {
                for f in &gecerli_yuzler {
                    ornekler.push(EgitimOrnek {
                        ozellik: ozellik_cikar(f),
                        etiket: lbl.clone(),
                    });
                }
                if let Ok(j) = serde_json::to_string_pretty(&ornekler) {
                    let _ = fs::write(base.join("sinif_egitim_acilar.json"), j);
                }
                if let Ok(mut s) = shared.lock() {
                    s.son_egitim_mesaj = format!("{} için +{} yüz örneği eklendi (Toplam: {}).", lbl, eklenen, ornekler.len());
                }
            } else if let Ok(mut s) = shared.lock() {
                s.son_egitim_mesaj = "Eğitim için kadrajda yüz bulunamadı!".to_string();
            }
        }

        let mut dinleyen = 0usize;
        let mut kitap = 0usize;
        let mut daginik = 0usize;
        let mut uyuyan = 0usize;
        let mut puan_top = 0.0f32;
        let mut kutular = Vec::with_capacity(gecerli_yuzler.len());

        for f in &gecerli_yuzler {
            if puan_aktif {
                let oz = ozellik_cikar(f);
                let (kod, et, p, renk) = siniflandir(oz, &ornekler);
                match kod {
                    "UYUYOR" => uyuyan += 1,
                    "DAGINIK" => daginik += 1,
                    "KITAP_NOT" => kitap += 1,
                    _ => dinleyen += 1,
                }
                puan_top += p;
                kutular.push(KutuEtiket {
                    x: f.x / w as f32,
                    y: f.y / h as f32,
                    w: f.w / w as f32,
                    h: f.h / h as f32,
                    etiket: format!("{} ({:.0}p)", et, p),
                    renk,
                });
            } else {
                kutular.push(KutuEtiket {
                    x: f.x / w as f32,
                    y: f.y / h as f32,
                    w: f.w / w as f32,
                    h: f.h / h as f32,
                    etiket: "Kişi".to_string(),
                    renk: Color32::from_rgb(160, 170, 185),
                });
            }
        }

        let kisi = gecerli_yuzler.len();
        let anlik_puan = if puan_aktif && kisi > 0 {
            puan_top / kisi as f32
        } else {
            0.0
        };

        seq += 1;
        if let Ok(mut s) = shared.lock() {
            s.seq = seq;
            s.w = w;
            s.h = h;
            s.rgb.clear();
            s.rgb.extend_from_slice(&rgb_buf[..w * h * 3]);
            s.cam_ok = true;
            s.cam_index = istenen;
            s.available_cams = avail_cams.clone();
            s.model_yuklu = !det_ptr.is_null();
            s.kutular = kutular;
            s.kisi_sayisi = kisi;
            s.dinleyen = dinleyen;
            s.kitap = kitap;
            s.daginik = daginik;
            s.uyuyan = uyuyan;
            s.anlik_puan = anlik_puan;
        }

        let sleep_ms = if target_fps <= 3 { 450 } else { 40 };
        thread::sleep(Duration::from_millis(sleep_ms));
    }

    if !cam_ptr.is_null() {
        unsafe { vb_close_camera(cam_ptr) };
    }
    if !det_ptr.is_null() {
        unsafe { vb_destroy_detector(det_ptr) };
    }
}

impl eframe::App for PhoenixApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let dt = self.son_tik.elapsed().as_secs_f64().clamp(0.0, 2.0);
        self.son_tik = Instant::now();

        let (seq, cam_ok, cam_idx, avail_cams, model_yuklu, kisi, dinleyen, kitap, daginik, uyuyan, anlik_puan, kutular, frame_w, frame_h, rgb_opt, egitim_msg) = {
            let mut s = self.shared.lock().unwrap();
            let rgb_copy = if s.seq != self.last_seq && !s.rgb.is_empty() {
                Some(s.rgb.clone())
            } else {
                None
            };
            let msg = std::mem::take(&mut s.son_egitim_mesaj);
            (
                s.seq,
                s.cam_ok,
                s.cam_index,
                s.available_cams.clone(),
                s.model_yuklu,
                s.kisi_sayisi,
                s.dinleyen,
                s.kitap,
                s.daginik,
                s.uyuyan,
                s.anlik_puan,
                s.kutular.clone(),
                s.w,
                s.h,
                rgb_copy,
                msg,
            )
        };

        if !egitim_msg.is_empty() {
            self.toast_goster(egitim_msg);
        }

        if let Some(rgb) = rgb_opt {
            self.last_seq = seq;
            let img = ColorImage::from_rgb([frame_w, frame_h], &rgb);
            if let Some(tex) = &mut self.cam_tex {
                tex.set(img, TextureOptions::LINEAR);
            } else {
                self.cam_tex = Some(ctx.load_texture("cam_prev", img, TextureOptions::LINEAR));
            }
        }

        let dinleyen_top = dinleyen + kitap;
        let (gun, aktif_ders) = self.aktif_ders();
        let now = Local::now();
        let saat_dk = format!("{:02}:{:02}", now.hour(), now.minute());

        if self.puan_aktif && cam_ok && kisi > 0 {
            self.oturum_ist.ekle(dt, kisi, dinleyen, kitap, anlik_puan);
            self.ders_ist.ekle(dt, kisi, dinleyen, kitap, anlik_puan);
            let oran = (dinleyen_top as f32 / kisi as f32) * 100.0;
            self.dinleme_pencere.push_back(oran);
            if self.dinleme_pencere.len() > 12 {
                self.dinleme_pencere.pop_front();
            }
            if self.dinleme_pencere.len() >= 6 {
                let ort_oran: f32 =
                    self.dinleme_pencere.iter().sum::<f32>() / self.dinleme_pencere.len() as f32;
                let soguma_bitti = self
                    .son_uyari
                    .map(|t| t.elapsed().as_secs() > 120)
                    .unwrap_or(true);
                if ort_oran < 45.0 && !self.uyari_acik && (!self.uyari_bekleme || soguma_bitti) {
                    self.uyari_acik = true;
                    self.uyari_bekleme = true;
                    self.son_uyari = Some(Instant::now());
                    cal_ses_dosyasi(&self.base, "gta");
                } else if ort_oran >= 50.0 {
                    self.uyari_bekleme = false;
                }
            }
        }

        if let Some(liste) = self.zil.gunluk_program.get(&gun).cloned() {
            for ders in liste {
                let anahtar = format!("{}_{}", now.format("%Y-%m-%d"), ders.no);
                if saat_dk == ders.bitis && !self.raporlanan_dersler.contains(&anahtar) {
                    if let Some(ozet) = rapor_kaydet(
                        &self.base,
                        &self.zil.sinif_bilgisi,
                        "DERS SONU",
                        &ders.ders_adi,
                        &ders.no,
                        &format!("{} - {}", ders.baslangic, ders.bitis),
                        &self.ders_ist,
                    ) {
                        self.gecmis_liste.insert(0, ozet);
                        self.toast_goster(format!("{} raporu kaydedildi.", ders.ders_adi));
                    }
                    self.ders_ist.sifirla();
                    self.raporlanan_dersler.push(anahtar);
                }
            }
        }

        let iptal_soguma = self
            .kapanis_iptal_son
            .map(|t| t.elapsed().as_secs() < 300)
            .unwrap_or(false);
        let saat_uygun = !self.zil.ders_bitince_bos_kapat || aktif_ders.is_none();
        if cam_ok && kisi == 0 && saat_uygun && !iptal_soguma {
            let bas = *self.bos_baslangic.get_or_insert_with(Instant::now);
            if bas.elapsed().as_secs() >= self.zil.bos_sinif_bekleme_sn && !self.kapanis_modal {
                self.kapanis_modal = true;
                self.kapanis_baslangic = Some(Instant::now());
            }
        } else {
            self.bos_baslangic = None;
            if self.kapanis_modal && kisi > 0 {
                self.kapanis_modal = false;
                self.kapanis_baslangic = None;
            }
        }

        let skor_goster = if !self.puan_aktif || kisi == 0 {
            if self.oturum_ist.ornek_sayisi > 0 && self.puan_aktif {
                (self.oturum_ist.puan_toplam / self.oturum_ist.ornek_sayisi as f64) as i32
            } else {
                0
            }
        } else {
            anlik_puan.round() as i32
        };

        egui::CentralPanel::default()
            .frame(Frame::none().fill(Color32::WHITE))
            .show(ctx, |ui| {
                let full = ui.max_rect();
                let p = ui.painter().clone();

                let drag_rect = Rect::from_min_size(full.min, Vec2::new(full.width() - 75.0, 56.0));
                if ui.allocate_rect(drag_rect, Sense::drag()).dragged() {
                    ctx.send_viewport_cmd(ViewportCommand::StartDrag);
                }

                let x_rect = Rect::from_min_size(
                    egui::pos2(full.max.x - 62.0, full.min.y + 12.0),
                    Vec2::new(48.0, 44.0),
                );
                p.rect_filled(x_rect, Rounding::same(8.0), Color32::from_rgb(185, 50, 50));
                p.text(
                    x_rect.center(),
                    Align2::CENTER_CENTER,
                    "X",
                    FontId::proportional(24.0),
                    Color32::WHITE,
                );
                if ui.allocate_rect(x_rect, Sense::click()).clicked() {
                    self.stop_flag.store(true, Ordering::Relaxed);
                    ctx.send_viewport_cmd(ViewportCommand::Close);
                }

                let pad_l = 26.0;
                let top_y = 66.0;
                let panel_w = (full.width() * 0.24).clamp(260.0, 325.0);
                let panel_h = full.height() - top_y - 24.0;
                let panel_rect = Rect::from_min_size(
                    egui::pos2(full.min.x + pad_l, full.min.y + top_y),
                    Vec2::new(panel_w, panel_h),
                );
                p.rect_filled(panel_rect, Rounding::same(18.0), Color32::BLACK);

                let rozet_rect = Rect::from_min_size(
                    egui::pos2(panel_rect.min.x + 14.0, panel_rect.min.y + 14.0),
                    Vec2::new(panel_w - 28.0, 46.0),
                );
                let sh_c = egui::pos2(rozet_rect.min.x + 18.0, rozet_rect.center().y);
                p.convex_polygon(
                    vec![
                        egui::pos2(sh_c.x - 12.0, sh_c.y - 12.0),
                        egui::pos2(sh_c.x + 12.0, sh_c.y - 12.0),
                        egui::pos2(sh_c.x + 12.0, sh_c.y + 3.0),
                        egui::pos2(sh_c.x, sh_c.y + 14.0),
                        egui::pos2(sh_c.x - 12.0, sh_c.y + 3.0),
                    ],
                    Color32::from_rgb(0, 200, 83),
                    Stroke::NONE,
                );
                p.line_segment(
                    [egui::pos2(sh_c.x - 5.0, sh_c.y), egui::pos2(sh_c.x - 1.0, sh_c.y + 5.0)],
                    Stroke::new(2.5, Color32::BLACK),
                );
                p.line_segment(
                    [egui::pos2(sh_c.x - 1.0, sh_c.y + 5.0), egui::pos2(sh_c.x + 6.0, sh_c.y - 4.0)],
                    Stroke::new(2.5, Color32::BLACK),
                );
                p.text(
                    egui::pos2(rozet_rect.min.x + 40.0, rozet_rect.min.y + 15.0),
                    Align2::LEFT_CENTER,
                    "Güncel Sürüm 3.12",
                    FontId::proportional(14.5),
                    Color32::WHITE,
                );
                let motor_yazi = if model_yuklu { "YuNET AI" } else { "YuNET Model Eksik" };
                p.text(
                    egui::pos2(rozet_rect.min.x + 40.0, rozet_rect.min.y + 33.0),
                    Align2::LEFT_CENTER,
                    motor_yazi,
                    FontId::proportional(11.5),
                    Color32::from_rgb(190, 200, 210),
                );
                if ui.allocate_rect(rozet_rect, Sense::click()).clicked() {
                    self.guncelleme_modal = true;
                }

                let gauge_r = (panel_w * 0.25).clamp(58.0, 74.0);
                let gauge_c = egui::pos2(panel_rect.center().x, rozet_rect.max.y + gauge_r + 22.0);
                let ring_w = 16.0;
                p.circle_stroke(gauge_c, gauge_r, Stroke::new(ring_w, Color32::from_rgb(42, 46, 54)));

                if self.puan_aktif && kisi > 0 {
                    let top = kisi as f32;
                    let r_din = dinleyen_top as f32 / top;
                    let r_dag = daginik as f32 / top;
                    let r_uyu = uyuyan as f32 / top;
                    let mut aci = -std::f32::consts::FRAC_PI_2;
                    let tam = std::f32::consts::TAU;
                    ciz_yay(&p, gauge_c, gauge_r, aci, aci + tam * r_din, ring_w, Color32::from_rgb(0, 200, 83));
                    aci += tam * r_din;
                    ciz_yay(&p, gauge_c, gauge_r, aci, aci + tam * r_dag, ring_w, Color32::from_rgb(255, 179, 0));
                    aci += tam * r_dag;
                    ciz_yay(&p, gauge_c, gauge_r, aci, aci + tam * r_uyu, ring_w, Color32::from_rgb(198, 40, 40));
                }

                let skor_txt = if self.puan_aktif {
                    format!("{}", skor_goster)
                } else {
                    "DUR".to_string()
                };
                p.text(
                    gauge_c,
                    Align2::CENTER_CENTER,
                    skor_txt,
                    FontId::proportional(if self.puan_aktif { 40.0 } else { 24.0 }),
                    Color32::WHITE,
                );

                let mut sy = gauge_c.y + gauge_r + 34.0;
                let lx = panel_rect.min.x + 20.0;
                p.text(
                    egui::pos2(lx, sy),
                    Align2::LEFT_CENTER,
                    format!("{} Kişi", kisi),
                    FontId::proportional(20.0),
                    Color32::WHITE,
                );
                let gec_r = Rect::from_min_size(
                    egui::pos2(panel_rect.max.x - 92.0, sy - 13.0),
                    Vec2::new(74.0, 26.0),
                );
                p.rect_filled(gec_r, Rounding::same(8.0), Color32::from_rgb(38, 44, 54));
                p.text(
                    gec_r.center(),
                    Align2::CENTER_CENTER,
                    "Geçmiş",
                    FontId::proportional(13.0),
                    Color32::WHITE,
                );
                if ui.allocate_rect(gec_r, Sense::click()).clicked() {
                    self.gecmis_modal = true;
                }

                sy += 30.0;
                let d_txt = if self.puan_aktif {
                    format!("Dersi dinleyen kişi: {}", dinleyen_top)
                } else {
                    "Dersi dinleyen kişi: —".to_string()
                };
                let dag_txt = if self.puan_aktif {
                    format!("Dikkati dağınık kişi: {}", daginik)
                } else {
                    "Dikkati dağınık kişi: —".to_string()
                };
                let uyu_txt = if self.puan_aktif {
                    format!("Uyuyan kişi: {}", uyuyan)
                } else {
                    "Uyuyan kişi: —".to_string()
                };
                for sat in [d_txt, dag_txt, uyu_txt] {
                    p.text(egui::pos2(lx, sy), Align2::LEFT_CENTER, sat, FontId::proportional(17.5), Color32::WHITE);
                    sy += 27.0;
                }

                let bt_h = 68.0;
                let bitir_h = 62.0;
                let gap = 10.0;
                let bitir_r = Rect::from_min_size(
                    egui::pos2(panel_rect.min.x + 12.0, panel_rect.max.y - bitir_h - 12.0),
                    Vec2::new(panel_w - 24.0, bitir_h),
                );
                let half_w = (panel_w - 24.0 - gap) * 0.5;
                let sifir_r = Rect::from_min_size(
                    egui::pos2(panel_rect.min.x + 12.0, bitir_r.min.y - bt_h - gap),
                    Vec2::new(half_w, bt_h),
                );
                let kayit_r = Rect::from_min_size(
                    egui::pos2(sifir_r.max.x + gap, sifir_r.min.y),
                    Vec2::new(half_w, bt_h),
                );

                p.rect_filled(sifir_r, Rounding::same(14.0), Color32::from_rgb(245, 224, 0));
                let sc = egui::pos2(sifir_r.center().x, sifir_r.min.y + 26.0);
                ciz_yay(&p, sc, 13.0, -2.1, 3.6, 3.2, Color32::BLACK);
                p.text(
                    egui::pos2(sifir_r.center().x, sifir_r.max.y - 16.0),
                    Align2::CENTER_CENTER,
                    "Sıfırla",
                    FontId::proportional(14.5),
                    Color32::BLACK,
                );
                if ui.allocate_rect(sifir_r, Sense::click()).clicked() {
                    self.oturum_ist.sifirla();
                    self.ders_ist.sifirla();
                    self.dinleme_pencere.clear();
                    self.uyari_bekleme = false;
                    self.uyari_acik = false;
                    self.toast_goster("Puan ve sayaçlar sıfırlandı.");
                }

                p.rect_filled(kayit_r, Rounding::same(14.0), Color32::WHITE);
                let fc = egui::pos2(kayit_r.center().x, kayit_r.min.y + 25.0);
                p.rect_filled(Rect::from_center_size(fc, Vec2::splat(22.0)), Rounding::same(3.0), Color32::BLACK);
                p.rect_filled(
                    Rect::from_center_size(egui::pos2(fc.x, fc.y - 6.0), Vec2::new(12.0, 7.0)),
                    Rounding::same(1.0),
                    Color32::WHITE,
                );
                p.rect_filled(
                    Rect::from_center_size(egui::pos2(fc.x, fc.y + 6.0), Vec2::new(13.0, 8.0)),
                    Rounding::same(1.0),
                    Color32::WHITE,
                );
                p.text(
                    egui::pos2(kayit_r.center().x, kayit_r.max.y - 16.0),
                    Align2::CENTER_CENTER,
                    "Anlık kayıt",
                    FontId::proportional(14.5),
                    Color32::BLACK,
                );
                if ui.allocate_rect(kayit_r, Sense::click()).clicked() {
                    let (ad, no, aralik) = if let Some(ref d) = aktif_ders {
                        (d.ders_adi.clone(), d.no.clone(), format!("{} - {}", d.baslangic, d.bitis))
                    } else {
                        ("Anlık Sınıf Ölçümü".to_string(), "ANLIK".to_string(), saat_dk.clone())
                    };
                    if let Some(oz) = rapor_kaydet(
                        &self.base,
                        &self.zil.sinif_bilgisi,
                        "ANLIK KAYIT",
                        &ad,
                        &no,
                        &aralik,
                        &self.oturum_ist,
                    ) {
                        self.gecmis_liste.insert(0, oz);
                        self.toast_goster("Anlık kayıt Masaüstü raporlarına eklendi.");
                    } else {
                        self.toast_goster("Kaydedilecek ölçüm verisi henüz yok.");
                    }
                }

                let (b_renk, b_yazi) = if self.puan_aktif {
                    (Color32::from_rgb(185, 50, 50), "Puan Kaydını Bitir")
                } else {
                    (Color32::from_rgb(0, 168, 72), "Puan Kaydını Başlat")
                };
                p.rect_filled(bitir_r, Rounding::same(14.0), b_renk);
                p.text(bitir_r.center(), Align2::CENTER_CENTER, b_yazi, FontId::proportional(19.0), Color32::WHITE);
                if ui.allocate_rect(bitir_r, Sense::click()).clicked() {
                    self.puan_aktif = !self.puan_aktif;
                    self.cmd.lock().unwrap().puan_aktif = self.puan_aktif;
                    if !self.puan_aktif {
                        self.uyari_acik = false;
                        self.dinleme_pencere.clear();
                    }
                }

                let cam_x = panel_rect.max.x + 18.0;
                let cam_w = full.max.x - cam_x - 26.0;
                let bar_h = 84.0;
                let cam_h = panel_h - bar_h - 10.0;
                let cam_rect = Rect::from_min_size(egui::pos2(cam_x, top_y), Vec2::new(cam_w, cam_h));
                p.rect_filled(cam_rect, Rounding::same(18.0), Color32::from_rgb(61, 61, 61));

                if self.kamera_gizli {
                    p.text(
                        cam_rect.center() - egui::vec2(0.0, 18.0),
                        Align2::CENTER_CENTER,
                        "Gizlilik Modu Aktif — Kamera Önizlemesi Gizlendi",
                        FontId::proportional(22.0),
                        Color32::WHITE,
                    );
                    p.text(
                        cam_rect.center() + egui::vec2(0.0, 18.0),
                        Align2::CENTER_CENTER,
                        format!("Arka planda anonim sayım sürüyor: {} Kişi", kisi),
                        FontId::proportional(16.0),
                        Color32::from_rgb(180, 225, 195),
                    );
                } else if cam_ok && self.cam_tex.is_some() {
                    if let Some(tex) = &self.cam_tex {
                        let iw = frame_w.max(1) as f32;
                        let ih = frame_h.max(1) as f32;
                        let oran = (cam_rect.width() / iw).min(cam_rect.height() / ih);
                        let draw_sz = Vec2::new(iw * oran, ih * oran);
                        let draw_r = Rect::from_center_size(cam_rect.center(), draw_sz);
                        ui.put(draw_r, egui::Image::from_texture(tex).fit_to_exact_size(draw_sz));

                        for k in &kutular {
                            let kr = Rect::from_min_size(
                                egui::pos2(draw_r.min.x + k.x * draw_sz.x, draw_r.min.y + k.y * draw_sz.y),
                                Vec2::new(k.w * draw_sz.x, k.h * draw_sz.y),
                            );
                            p.rect_stroke(kr, Rounding::same(4.0), Stroke::new(2.5, k.renk));
                            let tag_r = Rect::from_min_size(
                                egui::pos2(kr.min.x, (kr.min.y - 20.0).max(draw_r.min.y)),
                                Vec2::new(kr.width().max(92.0), 19.0),
                            );
                            p.rect_filled(tag_r, Rounding::same(3.0), k.renk);
                            p.text(
                                tag_r.center(),
                                Align2::CENTER_CENTER,
                                &k.etiket,
                                FontId::proportional(11.5),
                                Color32::BLACK,
                            );
                        }
                    }
                } else {
                    let t = ctx.input(|i| i.time) as f32;
                    let cc = cam_rect.center() - egui::vec2(0.0, 12.0);
                    for i in 0..8 {
                        let a = i as f32 * (std::f32::consts::TAU / 8.0) + t * 2.5;
                        let alpha = (60 + ((i as f32 / 8.0) * 195.0) as u8).min(255);
                        p.circle_filled(
                            egui::pos2(cc.x + 28.0 * a.cos(), cc.y + 28.0 * a.sin()),
                            6.5,
                            Color32::from_rgba_unmultiplied(180, 180, 180, alpha),
                        );
                    }
                    p.text(
                        cc + egui::vec2(0.0, 56.0),
                        Align2::CENTER_CENTER,
                        format!("CAM{:02}'e erişilemiyor", cam_idx),
                        FontId::proportional(16.0),
                        Color32::WHITE,
                    );
                }

                let bar_y = cam_rect.max.y + 14.0;
                let ikon_w = 78.0;
                let ikon_h = 46.0;
                let sp = ((cam_w - 5.0 * ikon_w - 190.0) / 5.0).clamp(12.0, 42.0);
                let mut bx = cam_x + 8.0;

                let r1 = Rect::from_min_size(egui::pos2(bx, bar_y), Vec2::new(ikon_w, ikon_h));
                p.rect_filled(r1, Rounding::same(16.0), Color32::BLACK);
                p.rect_filled(
                    Rect::from_center_size(r1.center() - egui::vec2(4.0, 0.0), Vec2::new(22.0, 16.0)),
                    Rounding::same(3.0),
                    Color32::WHITE,
                );
                p.convex_polygon(
                    vec![
                        r1.center() + egui::vec2(8.0, -3.0),
                        r1.center() + egui::vec2(16.0, -8.0),
                        r1.center() + egui::vec2(16.0, 8.0),
                        r1.center() + egui::vec2(8.0, 3.0),
                    ],
                    Color32::WHITE,
                    Stroke::NONE,
                );
                p.text(
                    egui::pos2(r1.center().x, r1.max.y + 16.0),
                    Align2::CENTER_CENTER,
                    "Video Aygıtını\nDeğiştir",
                    FontId::proportional(12.5),
                    Color32::BLACK,
                );
                if ui.allocate_rect(r1, Sense::click()).clicked() {
                    if avail_cams.len() > 1 {
                        let cur_pos = avail_cams.iter().position(|&c| c == cam_idx).unwrap_or(0);
                        let next_cam = avail_cams[(cur_pos + 1) % avail_cams.len()];
                        self.cmd.lock().unwrap().selected_cam = next_cam;
                        self.toast_goster(format!("Kamera değiştiriliyor: CAM{:02}", next_cam));
                    } else {
                        self.toast_goster("Başka USB kamera bulunamadı.");
                    }
                }
                bx += ikon_w + sp;

                let r2 = Rect::from_min_size(egui::pos2(bx, bar_y), Vec2::new(ikon_w, ikon_h));
                p.rect_filled(
                    r2,
                    Rounding::same(16.0),
                    if self.kamera_gizli { Color32::from_rgb(0, 150, 75) } else { Color32::BLACK },
                );
                p.circle_stroke(r2.center(), 10.0, Stroke::new(2.5, Color32::WHITE));
                p.circle_filled(r2.center(), 4.0, Color32::WHITE);
                if !self.kamera_gizli {
                    p.line_segment(
                        [r2.center() + egui::vec2(-14.0, 11.0), r2.center() + egui::vec2(14.0, -11.0)],
                        Stroke::new(3.0, Color32::WHITE),
                    );
                }
                p.text(
                    egui::pos2(r2.center().x, r2.max.y + 16.0),
                    Align2::CENTER_CENTER,
                    if self.kamera_gizli { "Kamerayı\nGöster" } else { "Kamera\nKapatma" },
                    FontId::proportional(12.5),
                    Color32::BLACK,
                );
                if ui.allocate_rect(r2, Sense::click()).clicked() {
                    self.kamera_gizli = !self.kamera_gizli;
                }
                bx += ikon_w + sp;

                let r3 = Rect::from_min_size(egui::pos2(bx, bar_y), Vec2::new(ikon_w, ikon_h));
                p.rect_filled(r3, Rounding::same(16.0), Color32::BLACK);
                p.circle_filled(r3.center(), 13.0, Color32::WHITE);
                p.line_segment(
                    [r3.center() - egui::vec2(7.0, 0.0), r3.center() + egui::vec2(7.0, 0.0)],
                    Stroke::new(3.0, Color32::BLACK),
                );
                p.line_segment(
                    [r3.center() - egui::vec2(0.0, 7.0), r3.center() + egui::vec2(0.0, 7.0)],
                    Stroke::new(3.0, Color32::BLACK),
                );
                p.text(
                    egui::pos2(r3.center().x, r3.max.y + 16.0),
                    Align2::CENTER_CENTER,
                    "Boş sınıf\neğitimi",
                    FontId::proportional(12.5),
                    Color32::BLACK,
                );
                if ui.allocate_rect(r3, Sense::click()).clicked() {
                    self.cmd.lock().unwrap().capture_empty_ref = true;
                }
                bx += ikon_w + sp;

                let r4 = Rect::from_min_size(egui::pos2(bx, bar_y), Vec2::new(ikon_w, ikon_h));
                p.rect_filled(r4, Rounding::same(16.0), Color32::BLACK);
                let sc4 = r4.center();
                p.convex_polygon(
                    vec![
                        egui::pos2(sc4.x, sc4.y - 14.0),
                        egui::pos2(sc4.x + 4.0, sc4.y - 4.0),
                        egui::pos2(sc4.x + 14.0, sc4.y),
                        egui::pos2(sc4.x + 4.0, sc4.y + 4.0),
                        egui::pos2(sc4.x, sc4.y + 14.0),
                        egui::pos2(sc4.x - 4.0, sc4.y + 4.0),
                        egui::pos2(sc4.x - 14.0, sc4.y),
                        egui::pos2(sc4.x - 4.0, sc4.y - 4.0),
                    ],
                    Color32::from_rgb(138, 128, 255),
                    Stroke::NONE,
                );
                p.text(
                    egui::pos2(r4.center().x, r4.max.y + 16.0),
                    Align2::CENTER_CENTER,
                    "AI Eğitimi",
                    FontId::proportional(12.5),
                    Color32::BLACK,
                );
                if ui.allocate_rect(r4, Sense::click()).clicked() {
                    self.ai_egitim_menu = true;
                }
                bx += ikon_w + sp;

                let r5 = Rect::from_min_size(egui::pos2(bx, bar_y), Vec2::new(ikon_w, ikon_h));
                p.rect_filled(r5, Rounding::same(16.0), Color32::BLACK);
                p.circle_stroke(r5.center(), 13.0, Stroke::new(2.5, Color32::WHITE));
                p.text(r5.center(), Align2::CENTER_CENTER, "i", FontId::proportional(18.0), Color32::WHITE);
                p.text(
                    egui::pos2(r5.center().x, r5.max.y + 16.0),
                    Align2::CENTER_CENTER,
                    "Kullanım\nTalimatları",
                    FontId::proportional(12.5),
                    Color32::BLACK,
                );
                if ui.allocate_rect(r5, Sense::click()).clicked() {
                    self.talimat_modal = true;
                }

                let fps_r = Rect::from_min_size(
                    egui::pos2(cam_rect.max.x - 186.0, bar_y),
                    Vec2::new(186.0, ikon_h),
                );
                p.rect_filled(fps_r, Rounding::same(22.0), Color32::BLACK);
                let left_fps = Rect::from_min_size(fps_r.min, Vec2::new(93.0, ikon_h));
                let right_fps = Rect::from_min_size(egui::pos2(fps_r.min.x + 93.0, fps_r.min.y), Vec2::new(93.0, ikon_h));
                if self.target_fps >= 10 {
                    p.rect_filled(left_fps, Rounding::same(22.0), Color32::from_rgb(0, 200, 83));
                } else {
                    p.rect_filled(right_fps, Rounding::same(22.0), Color32::from_rgb(0, 200, 83));
                }
                p.text(left_fps.center(), Align2::CENTER_CENTER, "24 FPS", FontId::proportional(14.5), Color32::WHITE);
                p.text(right_fps.center(), Align2::CENTER_CENTER, "2 FPS", FontId::proportional(14.5), Color32::WHITE);
                if ui.allocate_rect(left_fps, Sense::click()).clicked() {
                    self.target_fps = 24;
                    self.cmd.lock().unwrap().target_fps = 24;
                }
                if ui.allocate_rect(right_fps, Sense::click()).clicked() {
                    self.target_fps = 2;
                    self.cmd.lock().unwrap().target_fps = 2;
                }

                if let Some((ref msg, ts)) = self.toast {
                    if ts.elapsed().as_secs() < 4 {
                        let tr = Rect::from_center_size(
                            egui::pos2(cam_rect.center().x, cam_rect.min.y + 30.0),
                            Vec2::new(430.0, 34.0),
                        );
                        p.rect_filled(tr, Rounding::same(10.0), Color32::from_rgba_unmultiplied(15, 23, 42, 225));
                        p.text(tr.center(), Align2::CENTER_CENTER, msg, FontId::proportional(14.0), Color32::WHITE);
                    }
                }
            });

        if self.ai_egitim_menu {
            egui::Window::new("AI Eğitimi — Durum Seç")
                .collapsible(false)
                .resizable(false)
                .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
                .show(ctx, |ui| {
                    ui.label("Eğitmek istediğin sınıf durumuna tıkla (o an kadrajdaki tüm yüzler alınır):");
                    ui.add_space(8.0);
                    for (kod, etiket) in [
                        ("DINLIYOR", "Dersi Dinliyor (Tahta)"),
                        ("KITAP_NOT", "Kitap / Not Çalışıyor"),
                        ("DAGINIK", "Dikkati Dağınık"),
                        ("UYUYOR", "Uyuyor (herkes uyuma pozisyonundayken bas)"),
                    ] {
                        if ui.button(RichText::new(etiket).size(15.0)).clicked() {
                            self.cmd.lock().unwrap().train_label = Some(kod.to_string());
                            self.ai_egitim_menu = false;
                        }
                    }
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        if ui.button("Eğitim Verisini Sıfırla").clicked() {
                            self.cmd.lock().unwrap().reset_model = true;
                            self.ai_egitim_menu = false;
                        }
                        if ui.button("Kapat").clicked() {
                            self.ai_egitim_menu = false;
                        }
                    });
                });
        }

        if self.gecmis_modal {
            egui::Window::new("Geçmiş Kayıtlar ve Ders Raporları")
                .collapsible(false)
                .default_width(600.0)
                .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
                .show(ctx, |ui| {
                    if self.gecmis_liste.is_empty() {
                        ui.label("Henüz kaydedilmiş rapor yok.");
                    } else {
                        egui::ScrollArea::vertical().max_height(340.0).show(ui, |ui| {
                            for k in &self.gecmis_liste {
                                Frame::none()
                                    .fill(Color32::from_rgb(35, 41, 52))
                                    .rounding(Rounding::same(8.0))
                                    .inner_margin(Margin::same(10.0))
                                    .show(ui, |ui| {
                                        ui.label(
                                            RichText::new(format!("{} ({}) — {} [{}]", k.tarih, k.gun, k.ders, k.tur))
                                                .strong()
                                                .color(Color32::WHITE),
                                        );
                                        ui.label(
                                            RichText::new(format!(
                                                "Ort. {} kişi (max {}) | Dinleyen: {} | Ölçüm: {:.1} dk | Dinlenen: {:.1} dk | Puan: {:.1}/100 ({:.1}/500)",
                                                k.ort_kisi, k.max_kisi, k.ort_dinleyen, k.olcum_dk, k.dinlenen_dk, k.puan_100, k.puan_500
                                            ))
                                            .color(Color32::from_rgb(200, 215, 230)),
                                        );
                                    });
                                ui.add_space(6.0);
                            }
                        });
                    }
                    ui.add_space(8.0);
                    if ui.button("Kapat").clicked() {
                        self.gecmis_modal = false;
                    }
                });
        }

        if self.talimat_modal {
            egui::Window::new("Kullanım Talimatları")
                .collapsible(false)
                .resizable(false)
                .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
                .show(ctx, |ui| {
                    ui.label("Kullanım talimatları menüsü ilerleyen aşamada doldurulacaktır.");
                    if ui.button("Kapat").clicked() {
                        self.talimat_modal = false;
                    }
                });
        }

        if self.guncelleme_modal {
            egui::Window::new("Güncelleme Kontrolü")
                .collapsible(false)
                .resizable(false)
                .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
                .show(ctx, |ui| {
                    ui.label("Aktif Sürüm: 3.12 Phoenix (YuNET AI).");
                    ui.label("Çevrimiçi güncelleme kontrolü ilerleyen aşamada eklenecektir.");
                    if ui.button("Tamam").clicked() {
                        self.guncelleme_modal = false;
                    }
                });
        }

        if self.kapanis_modal {
            let gecen = self.kapanis_baslangic.map(|t| t.elapsed().as_secs()).unwrap_or(0);
            let kalan = 15i64 - gecen as i64;
            if kalan <= 0 {
                self.kapanis_modal = false;
                tahtayi_kapat();
            } else {
                egui::Window::new("SINIF BOŞ ALGILANDI")
                    .collapsible(false)
                    .resizable(false)
                    .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
                    .show(ctx, |ui| {
                        ui.label(
                            RichText::new(format!("Sınıfta kimse algılanmadı. Tahta {} sn içinde kapanacak.", kalan))
                                .size(16.0)
                                .color(Color32::from_rgb(248, 113, 113)),
                        );
                        ui.add_space(10.0);
                        if ui.button("İptal Et (Tahtayı Açık Tut)").clicked() {
                            self.kapanis_modal = false;
                            self.kapanis_baslangic = None;
                            self.kapanis_iptal_son = Some(Instant::now());
                        }
                    });
            }
        }

        self.bildirim_penceresi_ciz(ctx);

        let repaint_ms = if self.target_fps <= 3 { 250 } else { 40 };
        ctx.request_repaint_after(Duration::from_millis(repaint_ms));
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.stop_flag.store(true, Ordering::Relaxed);
    }
}

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: ViewportBuilder::default()
            .with_title("Sınıf AI V3.12 Phoenix")
            .with_inner_size([1280.0, 720.0])
            .with_min_inner_size([960.0, 580.0])
            .with_decorations(false),
        renderer: eframe::Renderer::Glow,
        ..Default::default()
    };
    eframe::run_native(
        "Sınıf AI V3.12 Phoenix",
        options,
        Box::new(|cc| Box::new(PhoenixApp::new(cc))),
    )
}