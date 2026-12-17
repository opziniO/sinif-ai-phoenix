use std::collections::HashMap;
use std::fs;
use std::io::BufReader;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant};

use eframe::egui::{
    self, Align2, Color32, ColorImage, FontData, FontDefinitions, FontFamily, FontId, Frame, Pos2,
    Rect, RichText, Rounding, Sense, Stroke, TextureHandle, TextureOptions, Vec2, ViewportBuilder,
    ViewportCommand,
};
use rand::seq::SliceRandom;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Soru {
    #[serde(default = "default_tip")]
    tip: String,
    kelime: String,
    #[serde(default)]
    tur: String,
    anlam: String,
    soru: String,
    secenekler: Vec<String>,
    dogru_index: usize,
    #[serde(default)]
    ipucu: String,
}

fn default_tip() -> String {
    "bosluk".to_string()
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct Skor {
    puan: i32,
    dogru: i32,
    yanlis: i32,
}

struct QuizVeri {
    meb: HashMap<String, HashMap<String, Vec<Soru>>>,
    ydt: HashMap<String, Vec<Soru>>,
}

fn app_base_dir() -> PathBuf {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(p) = exe.parent() {
            return p.to_path_buf();
        }
    }
    std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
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

fn cal_chime(base: &Path) {
    let klasorler = [base.join("assets/sounds"), base.join("assets"), base.to_path_buf()];
    let mut hedef: Option<PathBuf> = None;
    'dis: for k in &klasorler {
        if let Ok(rd) = fs::read_dir(k) {
            for ent in rd.flatten() {
                let p = ent.path();
                if let Some(ad) = p.file_name().and_then(|s| s.to_str()) {
                    let low = ad.to_lowercase();
                    if (low.ends_with(".mp3") || low.ends_with(".wav"))
                        && (low.contains("chime") || low.contains("ford"))
                    {
                        hedef = Some(p);
                        break 'dis;
                    }
                }
            }
        }
    }
    if let Some(yol) = hedef {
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

fn veri_yukle(base: &Path) -> QuizVeri {
    let yol = base.join("mufredat_sorulari.json");
    if let Ok(raw) = fs::read_to_string(&yol) {
        if let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw) {
            if val.get("meb").is_some() || val.get("ydt").is_some() {
                let meb = val
                    .get("meb")
                    .and_then(|v| serde_json::from_value(v.clone()).ok())
                    .unwrap_or_default();
                let ydt = val
                    .get("ydt")
                    .and_then(|v| serde_json::from_value(v.clone()).ok())
                    .unwrap_or_default();
                return QuizVeri { meb, ydt };
            }
        }
    }

    // Fallback ornek (mufredat_sorulari.json yoksa)
    let mut ydt = HashMap::new();
    ydt.insert(
        "Session 4 - Örnek".to_string(),
        vec![Soru {
            tip: "turkce".to_string(),
            kelime: "humour".to_string(),
            tur: "noun".to_string(),
            anlam: "espri, espri anlayışı".to_string(),
            soru: "HUMOUR".to_string(),
            secenekler: vec![
                "Espri, espri anlayışı".to_string(),
                "Okul".to_string(),
                "Homurdanmak".to_string(),
                "Kafa karıştırmak".to_string(),
            ],
            dogru_index: 0,
            ipucu: "An incredible sense of humour.".to_string(),
        }],
    );
    QuizVeri {
        meb: HashMap::new(),
        ydt,
    }
}

fn arka_plan_yukle(base: &Path, ctx: &egui::Context) -> Option<TextureHandle> {
    for rel in ["assets/quiz_bg.jpg", "assets/quiz_bg.png"] {
        let p = base.join(rel);
        if p.exists() {
            if let Ok(img) = image::open(&p) {
                let rgba = img.to_rgba8();
                let ci = ColorImage::from_rgba_unmultiplied(
                    [rgba.width() as usize, rgba.height() as usize],
                    rgba.as_raw(),
                );
                return Some(ctx.load_texture("quiz_bg", ci, TextureOptions::LINEAR));
            }
        }
    }
    None
}

struct KelimeApp {
    base: PathBuf,
    veri: QuizVeri,
    bg_tex: Option<TextureHandle>,
    sekme_ydt: bool,
    skor: Skor,
    aktif_soru: Soru,
    secilen: Option<usize>,
    sure_toplam: f32,
    kalan_sure: f32,
    son_tik: Instant,
    chime_caldi: bool,
}

impl KelimeApp {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        yukle_turkce_font(&cc.egui_ctx);
        let base = app_base_dir();
        let veri = veri_yukle(&base);
        let bg_tex = arka_plan_yukle(&base, &cc.egui_ctx);
        let skor: Skor = fs::read_to_string(base.join("sinif_skor.json"))
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();

        let mut app = Self {
            base,
            veri,
            bg_tex,
            sekme_ydt: true,
            skor,
            aktif_soru: Soru {
                tip: "turkce".to_string(),
                kelime: "humour".to_string(),
                tur: "noun".to_string(),
                anlam: "espri, espri anlayışı".to_string(),
                soru: "HUMOUR".to_string(),
                secenekler: vec!["A".into(), "B".into(), "C".into(), "D".into()],
                dogru_index: 0,
                ipucu: String::new(),
            },
            secilen: None,
            sure_toplam: 45.0,
            kalan_sure: 45.0,
            son_tik: Instant::now(),
            chime_caldi: false,
        };
        app.yeni_soru();
        app
    }

    fn skor_kaydet(&self) {
        if let Ok(j) = serde_json::to_string_pretty(&self.skor) {
            let _ = fs::write(self.base.join("sinif_skor.json"), j);
        }
    }

    fn yeni_soru(&mut self) {
        let mut rng = rand::thread_rng();
        let mut havuz: Vec<Soru> = Vec::new();
        if self.sekme_ydt || self.veri.meb.is_empty() {
            for liste in self.veri.ydt.values() {
                havuz.extend(liste.iter().cloned());
            }
        } else {
            for temalar in self.veri.meb.values() {
                for liste in temalar.values() {
                    havuz.extend(liste.iter().cloned());
                }
            }
        }
        if let Some(s) = havuz.choose(&mut rng) {
            self.aktif_soru = s.clone();
        }
        self.secilen = None;
        self.sure_toplam = 45.0;
        self.kalan_sure = 45.0;
        self.chime_caldi = false;
        self.son_tik = Instant::now();
    }
}

impl eframe::App for KelimeApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let dt = self.son_tik.elapsed().as_secs_f32().clamp(0.0, 0.5);
        self.son_tik = Instant::now();

        if self.secilen.is_none() {
            self.kalan_sure = (self.kalan_sure - dt).max(0.0);
            if self.kalan_sure <= 10.0 && self.kalan_sure > 0.0 && !self.chime_caldi {
                self.chime_caldi = true;
                cal_chime(&self.base);
            }
            if self.kalan_sure <= 0.0 {
                ctx.send_viewport_cmd(ViewportCommand::Close);
            }
        }

        egui::CentralPanel::default()
            .frame(Frame::none().fill(Color32::from_rgb(10, 46, 86)))
            .show(ctx, |ui| {
                let full = ui.max_rect();
                let p = ui.painter();

                // Arka plan gorseli veya mavi-amber gradyan
                if let Some(tex) = &self.bg_tex {
                    ui.put(full, egui::Image::from_texture(tex).fit_to_exact_size(full.size()));
                    p.rect_filled(full, Rounding::ZERO, Color32::from_rgba_unmultiplied(6, 20, 42, 85));
                } else {
                    p.rect_filled(full, Rounding::ZERO, Color32::from_rgb(12, 62, 114));
                    p.circle_filled(
                        egui::pos2(full.max.x * 0.72, full.max.y * 0.65),
                        full.width() * 0.35,
                        Color32::from_rgba_unmultiplied(235, 165, 50, 70),
                    );
                }

                // En ust kirmizi daralan sure cubugu
                let bar_h = 18.0;
                let bar_bg = Rect::from_min_size(full.min, Vec2::new(full.width(), bar_h));
                p.rect_filled(bar_bg, Rounding::ZERO, Color32::from_rgb(5, 22, 46));
                let oran = (self.kalan_sure / self.sure_toplam.max(1.0)).clamp(0.0, 1.0);
                let fill_r = Rect::from_min_size(full.min, Vec2::new(full.width() * oran, bar_h));
                p.rect_filled(fill_r, Rounding::ZERO, Color32::from_rgb(165, 10, 22));

                // Sol ust PUAN rozeti
                let puan_r = Rect::from_min_size(
                    egui::pos2(full.min.x + 18.0, full.min.y + 30.0),
                    Vec2::new(210.0, 44.0),
                );
                p.rect_filled(puan_r, Rounding::same(14.0), Color32::from_rgb(198, 72, 130));
                p.rect_filled(
                    Rect::from_min_size(puan_r.min, Vec2::new(105.0, 44.0)),
                    Rounding::same(14.0),
                    Color32::from_rgb(235, 76, 62),
                );
                p.text(
                    puan_r.center(),
                    Align2::CENTER_CENTER,
                    format!("PUAN: {}   {}D {}Y", self.skor.puan, self.skor.dogru, self.skor.yanlis),
                    FontId::proportional(17.5),
                    Color32::WHITE,
                );

                // Ust orta MEB | YDT sekme gecisi
                let tab_w = 220.0;
                let tab_r = Rect::from_center_size(
                    egui::pos2(full.center().x, full.min.y + 52.0),
                    Vec2::new(tab_w, 36.0),
                );
                p.rect_filled(tab_r, Rounding::same(12.0), Color32::from_rgba_unmultiplied(15, 23, 42, 190));
                let t_meb = Rect::from_min_size(tab_r.min, Vec2::new(tab_w * 0.5, 36.0));
                let t_ydt = Rect::from_min_size(egui::pos2(tab_r.min.x + tab_w * 0.5, tab_r.min.y), Vec2::new(tab_w * 0.5, 36.0));
                if !self.sekme_ydt {
                    p.rect_filled(t_meb, Rounding::same(12.0), Color32::from_rgb(2, 132, 199));
                } else {
                    p.rect_filled(t_ydt, Rounding::same(12.0), Color32::from_rgb(124, 58, 237));
                }
                p.text(t_meb.center(), Align2::CENTER_CENTER, "MEB", FontId::proportional(14.5), Color32::WHITE);
                p.text(t_ydt.center(), Align2::CENTER_CENTER, "11-12 YDT", FontId::proportional(14.5), Color32::WHITE);
                if ui.allocate_rect(t_meb, Sense::click()).clicked() && self.sekme_ydt {
                    self.sekme_ydt = false;
                    self.yeni_soru();
                }
                if ui.allocate_rect(t_ydt, Sense::click()).clicked() && !self.sekme_ydt {
                    self.sekme_ydt = true;
                    self.yeni_soru();
                }

                // Sag ust "sure ekle +60sn"
                let ek_r = Rect::from_min_size(
                    egui::pos2(full.max.x - 228.0, full.min.y + 30.0),
                    Vec2::new(210.0, 44.0),
                );
                p.rect_filled(ek_r, Rounding::same(14.0), Color32::from_rgb(165, 92, 215));
                p.rect_filled(
                    Rect::from_min_size(ek_r.min, Vec2::new(66.0, 44.0)),
                    Rounding::same(14.0),
                    Color32::from_rgb(235, 76, 62),
                );
                p.text(
                    ek_r.center(),
                    Align2::CENTER_CENTER,
                    "süre ekle +60sn",
                    FontId::proportional(17.0),
                    Color32::WHITE,
                );
                if ui.allocate_rect(ek_r, Sense::click()).clicked() {
                    self.kalan_sure += 60.0;
                    self.sure_toplam = self.sure_toplam.max(self.kalan_sure);
                    self.chime_caldi = false;
                }

                // Ana Kelime / Soru Basligi
                let baslik_yazi = if self.aktif_soru.tip == "turkce" {
                    self.aktif_soru.kelime.to_uppercase()
                } else {
                    self.aktif_soru.soru.clone()
                };
                let baslik_boyut = if baslik_yazi.len() <= 16 { 64.0 } else { 30.0 };
                let baslik_rect = Rect::from_center_size(
                    egui::pos2(full.center().x, full.min.y + 168.0),
                    Vec2::new(full.width() - 120.0, 120.0),
                );
                ui.put(
                    baslik_rect,
                    egui::Label::new(
                        RichText::new(baslik_yazi)
                            .size(baslik_boyut)
                            .color(Color32::WHITE)
                            .strong(),
                    )
                    .wrap(true),
                );

                // 2x2 Kahoot Butonlari
                let pad_x = full.width() * 0.055;
                let gap = 24.0;
                let btn_w = (full.width() - pad_x * 2.0 - gap) * 0.5;
                let btn_h = (full.height() * 0.145).clamp(88.0, 118.0);
                let start_y = full.min.y + full.height() * 0.34;
                let renkler = [
                    Color32::from_rgb(220, 46, 67),
                    Color32::from_rgb(43, 104, 176),
                    Color32::from_rgb(196, 150, 44),
                    Color32::from_rgb(40, 128, 50),
                ];

                for i in 0..4 {
                    if i >= self.aktif_soru.secenekler.len() {
                        break;
                    }
                    let col = (i % 2) as f32;
                    let row = (i / 2) as f32;
                    let br = Rect::from_min_size(
                        egui::pos2(full.min.x + pad_x + col * (btn_w + gap), start_y + row * (btn_h + gap)),
                        Vec2::new(btn_w, btn_h),
                    );
                    p.rect_filled(br, Rounding::same(18.0), renkler[i]);

                    if let Some(sec) = self.secilen {
                        if i == self.aktif_soru.dogru_index {
                            p.rect_stroke(br.expand(5.0), Rounding::same(22.0), Stroke::new(6.0, Color32::from_rgb(0, 235, 80)));
                        } else if i == sec {
                            p.rect_stroke(br.expand(5.0), Rounding::same(22.0), Stroke::new(6.0, Color32::from_rgb(255, 20, 45)));
                        }
                    }

                    // Sol beyaz geometrik ikonlar
                    let ic = egui::pos2(br.min.x + 56.0, br.center().y);
                    match i {
                        0 => {
                            p.convex_polygon(
                                vec![
                                    egui::pos2(ic.x, ic.y - 24.0),
                                    egui::pos2(ic.x - 24.0, ic.y + 20.0),
                                    egui::pos2(ic.x + 24.0, ic.y + 20.0),
                                ],
                                Color32::WHITE,
                                Stroke::NONE,
                            );
                        }
                        1 => {
                            p.convex_polygon(
                                vec![
                                    egui::pos2(ic.x, ic.y - 26.0),
                                    egui::pos2(ic.x + 26.0, ic.y),
                                    egui::pos2(ic.x, ic.y + 26.0),
                                    egui::pos2(ic.x - 26.0, ic.y),
                                ],
                                Color32::WHITE,
                                Stroke::NONE,
                            );
                        }
                        2 => {
                            p.circle_filled(ic, 23.0, Color32::WHITE);
                        }
                        _ => {
                            p.rect_filled(Rect::from_center_size(ic, Vec2::splat(44.0)), Rounding::same(4.0), Color32::WHITE);
                        }
                    }

                    p.text(
                        egui::pos2(br.min.x + 112.0, br.center().y),
                        Align2::LEFT_CENTER,
                        &self.aktif_soru.secenekler[i],
                        FontId::proportional(28.0),
                        Color32::WHITE,
                    );

                    if self.secilen.is_none() && ui.allocate_rect(br, Sense::click()).clicked() {
                        self.secilen = Some(i);
                        if i == self.aktif_soru.dogru_index {
                            self.skor.puan += 10;
                            self.skor.dogru += 1;
                        } else {
                            self.skor.yanlis += 1;
                        }
                        self.skor_kaydet();
                    }
                }

                // Aciklama satiri (cevaplandiktan sonra)
                if let Some(sec) = self.secilen {
                    let y_ack = start_y + 2.0 * btn_h + gap + 44.0;
                    let mesaj = if sec == self.aktif_soru.dogru_index {
                        format!(
                            "{}: {} demektir. Harika!",
                            self.aktif_soru.kelime.to_uppercase(),
                            self.aktif_soru.anlam
                        )
                    } else {
                        format!(
                            "{}: {} demektir. Bir dahakine!",
                            self.aktif_soru.kelime.to_uppercase(),
                            self.aktif_soru.anlam
                        )
                    };
                    p.text(
                        egui::pos2(full.center().x, y_ack),
                        Align2::CENTER_CENTER,
                        mesaj,
                        FontId::proportional(27.0),
                        Color32::WHITE,
                    );
                }

                // Sag alt DERSE GEC butonu (+ cevap sonrasi SONRAKI SORU)
                let dg_r = Rect::from_min_size(
                    egui::pos2(full.max.x - 246.0, full.max.y - 82.0),
                    Vec2::new(222.0, 62.0),
                );
                p.rect_filled(dg_r, Rounding::same(18.0), Color32::from_rgb(245, 42, 46));
                p.text(dg_r.center(), Align2::CENTER_CENTER, "DERSE GEÇ", FontId::proportional(24.0), Color32::WHITE);
                if ui.allocate_rect(dg_r, Sense::click()).clicked() {
                    ctx.send_viewport_cmd(ViewportCommand::Close);
                }

                if self.secilen.is_some() {
                    let nx_r = Rect::from_min_size(
                        egui::pos2(dg_r.min.x - 246.0, dg_r.min.y),
                        Vec2::new(228.0, 62.0),
                    );
                    p.rect_filled(nx_r, Rounding::same(18.0), Color32::from_rgb(2, 132, 199));
                    p.text(nx_r.center(), Align2::CENTER_CENTER, "SONRAKİ SORU →", FontId::proportional(21.0), Color32::WHITE);
                    if ui.allocate_rect(nx_r, Sense::click()).clicked() {
                        self.yeni_soru();
                    }
                }
            });

        ctx.request_repaint_after(Duration::from_millis(50));
    }
}

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: ViewportBuilder::default()
            .with_title("Sınıf AI V3.12 Phoenix — Kelime Oyunu")
            .with_inner_size([1280.0, 720.0])
            .with_min_inner_size([960.0, 580.0]),
        renderer: eframe::Renderer::Glow,
        ..Default::default()
    };
    eframe::run_native(
        "Kelime Oyunu",
        options,
        Box::new(|cc| Box::new(KelimeApp::new(cc))),
    )
}