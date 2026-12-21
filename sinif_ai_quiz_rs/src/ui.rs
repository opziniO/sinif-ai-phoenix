use crate::elo::{calc_elo_delta, cefr_rating, get_faceit_info, infer_cefr, FACEIT_TIERS};
use crate::firebase::{check_update_blocking, fetch_leaderboard_blocking, push_score_blocking, NetEvent};
use crate::models::{
    demo_leaderboard, get_active_badge, is_badge_unlocked, is_valid_birth_year, ActiveQuestion,
    BadgeDef, EditorMode, FirebaseAuthState, FirebaseConfig, LeaderboardEntry, MenuTab, Profile,
    QuestionItem, QuizOption, View, WordDir, BADGES,
};
use crate::storage::{
    clear_custom_base, data_dir, export_json_to_file, load_custom_base, load_embedded_bank,
    load_fb_auth, load_firebase_config, load_lb_cache, load_profile, load_user_questions,
    parse_dataset, save_custom_base, save_fb_auth, save_lb_cache, save_profile,
    save_user_questions,
};
use eframe::egui::{
    self, Align, Align2, Color32, FontData, FontDefinitions, FontFamily, Frame, Layout, Margin,
    Order, Pos2, Rect, RichText, Rounding, ScrollArea, Sense, Shape, Stroke, TextureHandle,
    TextureOptions, Vec2,
};
use rand::seq::SliceRandom;
use rand::Rng;
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::{Duration, Instant};

// Renk paleti (index.html ile birebir)
const BG_DARK: Color32 = Color32::from_rgb(13, 15, 18);
const CARD_WHITE: Color32 = Color32::from_rgb(255, 255, 255);
const SURFACE_GREY: Color32 = Color32::from_rgb(210, 212, 216);
const SURFACE_SOFT: Color32 = Color32::from_rgb(238, 240, 243);
const INK: Color32 = Color32::from_rgb(15, 17, 21);
const MUTED: Color32 = Color32::from_rgb(90, 98, 112);
const ORANGE: Color32 = Color32::from_rgb(255, 162, 0);
const RED_BTN: Color32 = Color32::from_rgb(230, 25, 60);
const BLUE_BTN: Color32 = Color32::from_rgb(11, 102, 195);
const GREEN_BTN: Color32 = Color32::from_rgb(40, 150, 20);
const OK_GREEN: Color32 = Color32::from_rgb(30, 168, 22);
const SWITCH_ON: Color32 = Color32::from_rgb(35, 214, 14);

const APP_VERSION: &str = env!("CARGO_PKG_VERSION");

pub struct QuizApp {
    view: View,
    menu_tab: MenuTab,
    profile: Profile,
    fb_cfg: FirebaseConfig,
    fb_auth: Option<FirebaseAuthState>,

    base_items: Vec<QuestionItem>,
    using_custom_base: bool,
    user_items: Vec<QuestionItem>,
    all_items: Vec<QuestionItem>,

    selected_cat: String,
    selected_dir: WordDir,
    timer_secs: u32, // 0 = rahat, 15 = süreli
    review_wrong_only: bool,

    active_q: Option<ActiveQuestion>,
    last_q_id: String,
    answered: bool,
    chosen_idx: Option<usize>,
    last_delta: i32,
    hint_open: bool,
    q_started_at: Instant,
    session_tick: Instant,

    // Modallar
    show_welcome: bool,
    welcome_birth: String,
    welcome_name: String,
    welcome_err: String,
    show_reset_modal: bool,

    // Soru editörü
    editor_mode: EditorMode,
    editing_id: Option<String>,
    ed_en: String,
    ed_tr: String,
    ed_sub: String,
    ed_mcq_q: String,
    ed_opts: [String; 4],
    ed_ans: usize,
    ed_cat: String,
    ed_cefr: String,
    ed_hint: String,
    json_paste: String,

    // Sıralama & Ağ
    lb_entries: Vec<LeaderboardEntry>,
    lb_status: String,
    net_tx: Sender<NetEvent>,
    net_rx: Receiver<NetEvent>,
    update_status: String,

    // Bildirim (toast)
    toast: Option<(String, Instant)>,

    // Görseller (opsiyonel; yoksa painter fallback çalışır)
    bg_tex: Option<TextureHandle>,
    badge_tex: HashMap<String, TextureHandle>,
}

impl QuizApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        install_turkish_fonts(&cc.egui_ctx);

        let mut visuals = egui::Visuals::light();
        visuals.panel_fill = BG_DARK;
        visuals.window_rounding = Rounding::same(20.0);
        cc.egui_ctx.set_visuals(visuals);

        let profile = load_profile();
        let fb_cfg = load_firebase_config();
        let fb_auth = load_fb_auth();

        let (base_items, using_custom_base) = match load_custom_base() {
            Some(c) if !c.is_empty() => (c, true),
            _ => (load_embedded_bank(), false),
        };
        let user_items = load_user_questions();

        let mut lb_entries = load_lb_cache();
        let lb_status = if lb_entries.is_empty() {
            lb_entries = demo_leaderboard();
            "Önizleme listesi (↻ Yenile ile canlı çek)".to_string()
        } else {
            "Önbellekten yüklendi".to_string()
        };

        let (net_tx, net_rx) = mpsc::channel();
        let show_welcome = !is_valid_birth_year(&profile.birth) || profile.name.trim().is_empty();

        let bg_tex = try_load_texture(&cc.egui_ctx, "bg_anitkabir", "assets/bg_anitkabir.png");
        let mut badge_tex = HashMap::new();
        for b in BADGES {
            if !b.img.is_empty() {
                if let Some(t) = try_load_texture(&cc.egui_ctx, b.id, b.img)
                    .or_else(|| {
                        if !b.alt_img.is_empty() {
                            try_load_texture(&cc.egui_ctx, b.id, b.alt_img)
                        } else {
                            None
                        }
                    })
                {
                    badge_tex.insert(b.id.to_string(), t);
                }
            }
        }

        let mut app = Self {
            view: View::Quiz,
            menu_tab: MenuTab::Mod,
            welcome_birth: profile.birth.clone(),
            welcome_name: profile.name.clone(),
            welcome_err: String::new(),
            show_welcome,
            show_reset_modal: false,
            profile,
            fb_cfg,
            fb_auth,
            base_items,
            using_custom_base,
            user_items,
            all_items: Vec::new(),
            selected_cat: "Tümü".to_string(),
            selected_dir: WordDir::EnTr,
            timer_secs: 0,
            review_wrong_only: false,
            active_q: None,
            last_q_id: String::new(),
            answered: false,
            chosen_idx: None,
            last_delta: 0,
            hint_open: false,
            q_started_at: Instant::now(),
            session_tick: Instant::now(),
            editor_mode: EditorMode::Pair,
            editing_id: None,
            ed_en: String::new(),
            ed_tr: String::new(),
            ed_sub: String::new(),
            ed_mcq_q: String::new(),
            ed_opts: [String::new(), String::new(), String::new(), String::new()],
            ed_ans: 0,
            ed_cat: "YDT Fiiller".to_string(),
            ed_cefr: "B1".to_string(),
            ed_hint: String::new(),
            json_paste: String::new(),
            lb_entries,
            lb_status,
            net_tx,
            net_rx,
            update_status: format!("Sürüm: {APP_VERSION}"),
            toast: None,
            bg_tex,
            badge_tex,
        };

        app.rebuild_pool();
        app.next_question();
        app
    }

    fn show_toast(&mut self, msg: impl Into<String>) {
        self.toast = Some((msg.into(), Instant::now()));
    }

    fn rebuild_pool(&mut self) {
        let mut seen = HashSet::new();
        let mut merged = Vec::new();
        for mut it in self.user_items.clone().into_iter().chain(self.base_items.clone()) {
            let key = if it.kind == "mcq" {
                format!("m:{}", it.question.to_lowercase())
            } else {
                format!("p:{}", it.en.to_lowercase())
            };
            if seen.insert(key) {
                if it.rating <= 0 {
                    it.cefr = infer_cefr(&it.cat, &it.cefr);
                    it.rating = cefr_rating(&it.cefr);
                }
                merged.push(it);
            }
        }
        self.all_items = merged;
    }

    fn categories(&self) -> Vec<String> {
        let mut cats: Vec<String> = Vec::new();
        cats.push("Tümü".to_string());
        for it in &self.all_items {
            if !it.cat.trim().is_empty() && !cats.contains(&it.cat) {
                cats.push(it.cat.clone());
            }
        }
        cats
    }

    fn pick_next_item(&self) -> Option<QuestionItem> {
        let mut pool: Vec<&QuestionItem> = if self.review_wrong_only {
            self.all_items
                .iter()
                .filter(|x| self.profile.wrong_ids.contains(&x.id))
                .collect()
        } else if self.selected_cat == "Tümü" {
            self.all_items.iter().collect()
        } else {
            self.all_items
                .iter()
                .filter(|x| x.cat == self.selected_cat)
                .collect()
        };

        if pool.is_empty() {
            pool = self.all_items.iter().collect();
        }
        if pool.is_empty() {
            return None;
        }

        let mut rng = rand::thread_rng();
        let filtered: Vec<&QuestionItem> = if pool.len() > 1 {
            pool.iter()
                .copied()
                .filter(|x| x.id != self.last_q_id)
                .collect()
        } else {
            pool.clone()
        };
        let active_pool = if filtered.is_empty() { &pool } else { &filtered };

        // Oyuncu Elo'suna yakın soruları önceliklendir (dengeli zorluk)
        let target = self.profile.elo;
        let near: Vec<&QuestionItem> = active_pool
            .iter()
            .copied()
            .filter(|x| (x.rating - target).abs() <= 750)
            .collect();

        if !near.is_empty() && rng.gen_bool(0.72) {
            near.choose(&mut rng).copied().cloned()
        } else {
            active_pool.choose(&mut rng).copied().cloned()
        }
    }

    fn next_question(&mut self) {
        let Some(item) = self.pick_next_item() else {
            self.active_q = None;
            return;
        };
        self.last_q_id = item.id.clone();
        self.answered = false;
        self.chosen_idx = None;
        self.hint_open = false;
        self.last_delta = 0;
        self.q_started_at = Instant::now();

        let mut rng = rand::thread_rng();
        if item.kind == "mcq" {
            let mut opts: Vec<QuizOption> = item
                .options
                .iter()
                .enumerate()
                .map(|(i, t)| QuizOption {
                    text: t.clone(),
                    correct: i == item.answer_idx,
                })
                .collect();
            opts.shuffle(&mut rng);
            opts.truncate(4);
            let sub = if item.sub.is_empty() {
                item.cat.to_uppercase()
            } else {
                item.sub.to_uppercase()
            };
            let hint = if item.ex.is_empty() {
                format!("Zorluk: {} (R: {})", item.cefr, item.rating)
            } else {
                item.ex.clone()
            };
            self.active_q = Some(ActiveQuestion {
                item,
                dir_label: "TEST".into(),
                prompt: String::new(), // doldurulacak
                sub,
                options: opts,
                hint,
            });
            if let Some(aq) = &mut self.active_q {
                aq.prompt = aq.item.question.clone();
            }
            return;
        }

        let is_en_tr = match self.selected_dir {
            WordDir::EnTr => true,
            WordDir::TrEn => false,
            WordDir::Mix => rng.gen_bool(0.5),
        };
        let prompt = if is_en_tr { item.en.clone() } else { item.tr.clone() };
        let ans = if is_en_tr { item.tr.clone() } else { item.en.clone() };

        let mut near_others: Vec<&QuestionItem> = self
            .all_items
            .iter()
            .filter(|x| x.kind == "pair" && x.id != item.id && (x.rating - item.rating).abs() <= 900)
            .collect();
        let mut fallback: Vec<&QuestionItem> = self
            .all_items
            .iter()
            .filter(|x| x.kind == "pair" && x.id != item.id)
            .collect();
        near_others.shuffle(&mut rng);
        fallback.shuffle(&mut rng);

        let mut seen = HashSet::new();
        seen.insert(ans.to_lowercase());
        let mut options = vec![QuizOption { text: ans, correct: true }];

        for cand in near_others.into_iter().chain(fallback) {
            if options.len() >= 4 {
                break;
            }
            let val = if is_en_tr { &cand.tr } else { &cand.en };
            if seen.insert(val.to_lowercase()) {
                options.push(QuizOption {
                    text: val.clone(),
                    correct: false,
                });
            }
        }
        options.shuffle(&mut rng);

        let sub = if is_en_tr {
            if item.sub.is_empty() {
                item.cat.to_uppercase()
            } else {
                item.sub.to_uppercase()
            }
        } else {
            item.cat.to_uppercase()
        };
        let hint = if item.ex.is_empty() {
            format!("Kategori: {} · Seviye: {}", item.cat, item.cefr)
        } else {
            item.ex.clone()
        };

        self.active_q = Some(ActiveQuestion {
            item,
            dir_label: if is_en_tr { "EN → TR".into() } else { "TR → EN".into() },
            prompt,
            sub,
            options,
            hint,
        });
    }

    fn answer(&mut self, choice_idx: Option<usize>) {
        if self.answered {
            return;
        }
        let Some(aq) = self.active_q.clone() else { return };
        self.answered = true;
        self.chosen_idx = choice_idx;

        let is_correct = choice_idx
            .and_then(|i| aq.options.get(i))
            .map(|o| o.correct)
            .unwrap_or(false);
        let timed = self.timer_secs > 0;
        let (delta, next_elo) = calc_elo_delta(self.profile.elo, aq.item.rating, is_correct, timed);

        self.last_delta = delta;
        self.profile.elo = next_elo;
        if next_elo > self.profile.elo_peak {
            self.profile.elo_peak = next_elo;
        }
        if timed {
            self.profile.played_timed = true;
        }

        if is_correct {
            self.profile.correct += 1;
            self.profile.streak += 1;
            if self.profile.streak > self.profile.best_streak {
                self.profile.best_streak = self.profile.streak;
            }
            if timed {
                self.profile.timed_wins += 1;
            }
            self.profile.wrong_ids.retain(|id| id != &aq.item.id);
            if aq.item.en.eq_ignore_ascii_case("humour") {
                self.profile.humour_mastered = true;
            }
        } else {
            self.profile.wrong += 1;
            self.profile.streak = 0;
            if !self.profile.wrong_ids.contains(&aq.item.id) {
                self.profile.wrong_ids.push(aq.item.id.clone());
            }
        }

        save_profile(&self.profile);
    }

    fn spawn_fetch_lb(&mut self) {
        self.lb_status = "Yükleniyor...".to_string();
        let tx = self.net_tx.clone();
        let cfg = self.fb_cfg.clone();
        thread::spawn(move || {
            let _ = tx.send(fetch_leaderboard_blocking(&cfg));
        });
    }

    fn spawn_push_score(&mut self) {
        self.lb_status = "Gönderiliyor...".to_string();
        let tx = self.net_tx.clone();
        let cfg = self.fb_cfg.clone();
        let auth = self.fb_auth.clone();
        let profile = self.profile.clone();
        let lv = get_faceit_info(profile.elo).tier.lv;
        let badge = get_active_badge(&profile, lv).id.to_string();
        thread::spawn(move || {
            let _ = tx.send(push_score_blocking(&cfg, auth, &profile, &badge));
        });
    }

    fn spawn_check_update(&mut self) {
        self.update_status = "Kontrol ediliyor...".to_string();
        let tx = self.net_tx.clone();
        let url = self.fb_cfg.version_url.clone();
        thread::spawn(move || {
            let _ = tx.send(check_update_blocking(&url, APP_VERSION));
        });
    }

    fn poll_net(&mut self) {
        while let Ok(ev) = self.net_rx.try_recv() {
            match ev {
                NetEvent::LeaderboardLoaded { entries, status } => {
                    if !entries.is_empty() {
                        save_lb_cache(&entries);
                        self.lb_entries = entries;
                        // Sıra rozeti kontrolü
                        if let Some(uid) = self.fb_auth.as_ref().map(|a| &a.uid) {
                            if let Some(pos) = self.lb_entries.iter().position(|e| &e.uid == uid) {
                                let rank = (pos + 1) as u32;
                                if self.profile.best_rank == 0 || rank < self.profile.best_rank {
                                    self.profile.best_rank = rank;
                                }
                                if rank == 1 {
                                    self.profile.ever_top1 = true;
                                }
                                save_profile(&self.profile);
                            }
                        }
                    }
                    self.lb_status = status;
                }
                NetEvent::ScorePushed { ok, auth, message } => {
                    if let Some(a) = auth {
                        save_fb_auth(&a);
                        self.fb_auth = Some(a);
                    }
                    self.lb_status = message.clone();
                    self.show_toast(message);
                    if ok {
                        self.spawn_fetch_lb();
                    }
                }
                NetEvent::UpdateChecked { message } => {
                    self.update_status = message.clone();
                    self.show_toast(message);
                }
            }
        }
    }

    fn draw_background(&self, ui: &mut egui::Ui, rect: Rect) {
        let p = ui.painter();
        p.rect_filled(rect, 0.0, BG_DARK);

        if let Some(tex) = &self.bg_tex {
            let img_rect = rect;
            p.image(
                tex.id(),
                img_rect,
                Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(1.0, 1.0)),
                Color32::from_white_alpha(140),
            );
            p.rect_filled(rect, 0.0, Color32::from_black_alpha(115));
        } else {
            // Minimal Anıtkabir sütun silüeti yedeği (tamamen çevrimdışı)
            let w = rect.width();
            let h = rect.height();
            let base_y = h * 0.72;
            let mw = (w * 0.85).min(560.0);
            let left = rect.center().x - mw / 2.0;

            p.rect_filled(
                Rect::from_min_size(Pos2::new(left, base_y - 160.0), Vec2::new(mw, 26.0)),
                0.0,
                Color32::from_rgb(52, 56, 62),
            );
            p.rect_filled(
                Rect::from_min_size(Pos2::new(left + 12.0, base_y - 134.0), Vec2::new(mw - 24.0, 134.0)),
                0.0,
                Color32::from_rgb(24, 27, 32),
            );
            let cols = 8;
            let gap = (mw - 48.0) / cols as f32;
            for i in 0..cols {
                let x = left + 24.0 + i as f32 * gap + gap * 0.25;
                p.rect_filled(
                    Rect::from_min_size(Pos2::new(x, base_y - 134.0), Vec2::new(gap * 0.36, 134.0)),
                    0.0,
                    Color32::from_rgb(66, 70, 78),
                );
            }
            p.rect_filled(
                Rect::from_min_size(Pos2::new(left - 24.0, base_y), Vec2::new(mw + 48.0, 18.0)),
                0.0,
                Color32::from_rgb(44, 48, 54),
            );
            p.rect_filled(
                Rect::from_min_size(Pos2::new(left - 44.0, base_y + 18.0), Vec2::new(mw + 88.0, 26.0)),
                0.0,
                Color32::from_rgb(30, 33, 38),
            );
        }
    }

    fn draw_topbar(&mut self, ui: &mut egui::Ui) {
        let info = get_faceit_info(self.profile.elo);
        Frame::none()
            .fill(CARD_WHITE)
            .rounding(Rounding::same(999.0))
            .inner_margin(Margin::symmetric(12.0, 8.0))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let (gauge_resp, painter) = ui.allocate_painter(Vec2::splat(40.0), Sense::click());
                    draw_faceit_gauge(&painter, gauge_resp.rect.center(), 18.0, self.profile.elo);
                    if gauge_resp.clicked() {
                        self.view = View::Menu;
                        self.menu_tab = MenuTab::Elo;
                    }

                    let elo_btn = ui.add(
                        egui::Label::new(
                            RichText::new(format!("{}", info.elo))
                                .size(22.0)
                                .strong()
                                .color(INK),
                        )
                        .sense(Sense::click()),
                    );
                    if elo_btn.clicked() {
                        self.view = View::Menu;
                        self.menu_tab = MenuTab::Elo;
                    }

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let gear_txt = if self.view == View::Settings { "✕" } else { "⚙" };
                        if icon_pill_button(ui, gear_txt, 20.0).clicked() {
                            self.view = if self.view == View::Settings {
                                View::Quiz
                            } else {
                                View::Settings
                            };
                        }
                        if icon_pill_button(ui, "≡", 22.0).clicked() {
                            self.view = if self.view == View::Menu {
                                View::Quiz
                            } else {
                                View::Menu
                            };
                        }
                        let lb_txt = if self.view == View::Leaderboard { "✕" } else { "🏆" };
                        if icon_pill_button(ui, lb_txt, 17.0).clicked() {
                            if self.view == View::Leaderboard {
                                self.view = View::Quiz;
                            } else {
                                self.view = View::Leaderboard;
                                self.spawn_fetch_lb();
                            }
                        }
                    });
                });
            });
    }

    fn draw_quiz_view(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let Some(aq) = self.active_q.clone() else {
            ui.label(RichText::new("Soru havuzu boş.").color(Color32::WHITE));
            return;
        };

        let mut timeout_hit = false;
        let mut timer_frac = 0.0_f32;
        if self.timer_secs > 0 && !self.answered {
            let elapsed = self.q_started_at.elapsed().as_secs_f32();
            let total = self.timer_secs as f32;
            timer_frac = (1.0 - elapsed / total).clamp(0.0, 1.0);
            if elapsed >= total {
                timeout_hit = true;
            } else {
                ctx.request_repaint_after(Duration::from_millis(50));
            }
        }
        if timeout_hit {
            self.answer(None);
        }

        let mut clicked_opt: Option<usize> = None;
        let mut go_next = false;

        Frame::none()
            .fill(CARD_WHITE)
            .rounding(Rounding::same(28.0))
            .inner_margin(Margin::symmetric(18.0, 18.0))
            .show(ui, |ui| {
                // Süre çubuğu
                if self.timer_secs > 0 {
                    let (bar_rect, _) = ui.allocate_exact_size(
                        Vec2::new(ui.available_width(), 6.0),
                        Sense::hover(),
                    );
                    let p = ui.painter();
                    p.rect_filled(bar_rect, 3.0, SURFACE_SOFT);
                    let fill_col = if timer_frac < 0.3 { RED_BTN } else { ORANGE };
                    let fill_rect = Rect::from_min_size(
                        bar_rect.min,
                        Vec2::new(bar_rect.width() * timer_frac, bar_rect.height()),
                    );
                    p.rect_filled(fill_rect, 3.0, fill_col);
                    ui.add_space(10.0);
                }

                // Üst rozet satırı + ipucu butonu
                ui.horizontal(|ui| {
                    meta_pill(ui, &format!("{} · {}", aq.item.cefr, aq.item.rating), SURFACE_SOFT, INK);
                    meta_pill(ui, &aq.dir_label, SURFACE_SOFT, INK);
                    if self.profile.streak >= 2 {
                        meta_pill(
                            ui,
                            &format!("SERİ {}", self.profile.streak),
                            ORANGE,
                            Color32::WHITE,
                        );
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let qbtn = egui::Button::new(
                            RichText::new("?").size(16.0).strong().color(INK),
                        )
                        .fill(SURFACE_SOFT)
                        .rounding(Rounding::same(999.0))
                        .min_size(Vec2::splat(30.0));
                        if ui.add(qbtn).clicked() {
                            self.hint_open = !self.hint_open;
                        }
                    });
                });

                ui.add_space(18.0);

                // Kelime / Soru metni
                let len = aq.prompt.chars().count();
                let (font_size, display_text) = if len > 42 {
                    (19.0, aq.prompt.clone())
                } else if len > 18 {
                    (25.0, aq.prompt.clone())
                } else {
                    (34.0, aq.prompt.to_uppercase())
                };

                ui.vertical_centered(|ui| {
                    ui.label(
                        RichText::new(display_text)
                            .size(font_size)
                            .strong()
                            .color(Color32::from_rgb(9, 10, 13)),
                    );
                    ui.add_space(4.0);
                    ui.label(RichText::new(&aq.sub).size(12.0).strong().color(ORANGE));
                });

                if self.hint_open {
                    ui.add_space(10.0);
                    Frame::none()
                        .fill(Color32::from_rgb(243, 244, 246))
                        .stroke(Stroke::new(1.0, Color32::from_rgb(215, 219, 224)))
                        .rounding(Rounding::same(14.0))
                        .inner_margin(Margin::symmetric(12.0, 9.0))
                        .show(ui, |ui| {
                            ui.label(RichText::new(&aq.hint).size(13.0).color(INK));
                        });
                }

                ui.add_space(18.0);

                // 4 Şık
                let base_colors = [RED_BTN, BLUE_BTN, ORANGE, GREEN_BTN];
                let w = ui.available_width();
                for (i, opt) in aq.options.iter().enumerate() {
                    let bg = if self.answered {
                        if opt.correct {
                            OK_GREEN
                        } else if self.chosen_idx == Some(i) {
                            Color32::from_rgb(185, 28, 28)
                        } else {
                            Color32::from_rgb(180, 186, 196)
                        }
                    } else {
                        base_colors[i % 4]
                    };
                    let txt_col = Color32::WHITE;
                    let btn = egui::Button::new(
                        RichText::new(&opt.text).size(16.0).strong().color(txt_col),
                    )
                    .fill(bg)
                    .rounding(Rounding::same(18.0))
                    .wrap();

                    let resp = ui.add_sized([w, 56.0], btn);
                    if resp.clicked() && !self.answered {
                        clicked_opt = Some(i);
                    }
                    ui.add_space(10.0);
                }

                // Cevap sonrası alt bar
                if self.answered {
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        let (delta_str, delta_col) = if self.last_delta >= 0 {
                            (format!("+{} ELO", self.last_delta), OK_GREEN)
                        } else {
                            (format!("{} ELO", self.last_delta), RED_BTN)
                        };
                        meta_pill(ui, &delta_str, delta_col, Color32::WHITE);

                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let next_btn = egui::Button::new(
                                RichText::new("SONRAKİ →")
                                    .size(14.0)
                                    .strong()
                                    .color(Color32::WHITE),
                            )
                            .fill(INK)
                            .rounding(Rounding::same(999.0))
                            .min_size(Vec2::new(124.0, 40.0));
                            if ui.add(next_btn).clicked() {
                                go_next = true;
                            }
                        });
                    });
                }
            });

        if let Some(i) = clicked_opt {
            self.answer(Some(i));
        }
        if go_next {
            self.next_question();
        }
    }

    fn draw_settings_view(&mut self, ui: &mut egui::Ui) {
        let info = get_faceit_info(self.profile.elo);
        let lv = info.tier.lv;
        let mut changed = false;

        ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            Frame::none()
                .fill(CARD_WHITE)
                .rounding(Rounding::same(28.0))
                .inner_margin(Margin::symmetric(16.0, 18.0))
                .show(ui, |ui| {
                    ui.vertical_centered(|ui| {
                        ui.label(RichText::new("AYARLAR").size(25.0).strong().color(INK));
                    });
                    ui.add_space(12.0);

                    // Anahtarlar
                    if toggle_row(ui, "BİLDİRİMLER", &mut self.profile.notif) {
                        changed = true;
                    }
                    if toggle_row(ui, "SES EFEKTLERİ", &mut self.profile.sound) {
                        changed = true;
                    }
                    if toggle_row(ui, "OTOMATİK GÜNCELLEME", &mut self.profile.auto_update) {
                        changed = true;
                    }

                    ui.add_space(10.0);

                    // Hesap ayarları
                    grey_card(ui, |ui| {
                        ui.label(RichText::new("HESAP AYARLARI:").size(13.0).strong().color(INK));
                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            ui.allocate_ui(Vec2::new(92.0, 28.0), |ui| {
                                ui.label(RichText::new("İSİM").size(12.0).strong().color(INK));
                            });
                            let r = ui.add(
                                egui::TextEdit::singleline(&mut self.profile.name)
                                    .desired_width(f32::INFINITY)
                                    .char_limit(20),
                            );
                            if r.changed() {
                                self.profile.name = self.profile.name.to_uppercase();
                                changed = true;
                            }
                        });
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            ui.allocate_ui(Vec2::new(92.0, 28.0), |ui| {
                                ui.label(RichText::new("DOĞUM YILI").size(12.0).strong().color(INK));
                            });
                            let r = ui.add(
                                egui::TextEdit::singleline(&mut self.profile.birth)
                                    .desired_width(f32::INFINITY)
                                    .hint_text("Örn: 2008")
                                    .char_limit(4),
                            );
                            if r.changed() && is_valid_birth_year(&self.profile.birth) {
                                changed = true;
                            }
                        });
                        ui.add_space(8.0);
                        ui.label(RichText::new("ROZETLER").size(12.0).strong().color(INK));
                        ui.add_space(4.0);

                        egui::Grid::new("badges_grid").spacing([6.0, 6.0]).show(ui, |ui| {
                            for (idx, b) in BADGES.iter().enumerate() {
                                let unlocked = is_badge_unlocked(b.id, &self.profile, lv);
                                let selected = get_active_badge(&self.profile, lv).id == b.id;
                                if self.badge_chip(ui, b, unlocked, selected).clicked() && unlocked {
                                    self.profile.badge = b.id.to_string();
                                    changed = true;
                                }
                                if (idx + 1) % 4 == 0 {
                                    ui.end_row();
                                }
                            }
                        });
                    });

                    ui.add_space(10.0);

                    // Oyun geçmişi
                    grey_card(ui, |ui| {
                        let mins = self.profile.play_sec / 60;
                        let total = self.profile.correct + self.profile.wrong;
                        ui.label(RichText::new("OYUN GEÇMİŞİ").size(13.0).strong().color(INK));
                        ui.label(RichText::new(format!("OYNANAN SÜRE: {mins} DK")).size(11.5).color(MUTED));
                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(format!("{total}")).size(30.0).strong().color(INK));
                            ui.add_space(12.0);
                            meta_pill(ui, &format!("D: {}", self.profile.correct), OK_GREEN, Color32::WHITE);
                            meta_pill(ui, &format!("Y: {}", self.profile.wrong), RED_BTN, Color32::WHITE);
                        });
                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            let (g_resp, painter) = ui.allocate_painter(Vec2::splat(36.0), Sense::hover());
                            draw_faceit_gauge(&painter, g_resp.rect.center(), 16.0, self.profile.elo);
                            ui.label(RichText::new(format!("{}", self.profile.elo)).size(22.0).strong().color(INK));
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.label(
                                    RichText::new(format!("REKOR: {}", self.profile.elo_peak))
                                        .size(12.0)
                                        .strong()
                                        .color(BLUE_BTN),
                                );
                            });
                        });
                    });

                    ui.add_space(10.0);

                    // Güncelleme & Veri yolu
                    grey_card(ui, |ui| {
                        ui.label(RichText::new("GÜNCELLEME & VERİ").size(13.0).strong().color(INK));
                        ui.label(RichText::new(&self.update_status).size(11.5).color(MUTED));
                        ui.label(
                            RichText::new(format!("Kayıt klasörü: {}", data_dir().display()))
                                .size(10.5)
                                .color(MUTED),
                        );
                        ui.add_space(4.0);
                        if pill_btn(ui, "Güncelleme Kontrol", BLUE_BTN, Color32::WHITE, ui.available_width()).clicked() {
                            self.spawn_check_update();
                        }
                    });

                    ui.add_space(10.0);
                    let half = (ui.available_width() - 8.0) / 2.0;
                    ui.horizontal(|ui| {
                        if pill_btn(ui, "Skoru Sıfırla", SURFACE_SOFT, INK, half).clicked() {
                            self.show_reset_modal = true;
                        }
                        if pill_btn(ui, "Oyuna Dön", INK, Color32::WHITE, half).clicked() {
                            self.view = View::Quiz;
                        }
                    });
                });
        });

        if changed {
            save_profile(&self.profile);
        }
    }

    fn badge_chip(&self, ui: &mut egui::Ui, b: &BadgeDef, unlocked: bool, selected: bool) -> egui::Response {
        let fill = if selected {
            Color32::from_rgb(255, 244, 214)
        } else if unlocked {
            CARD_WHITE
        } else {
            Color32::from_rgb(225, 228, 232)
        };
        let stroke = if selected {
            Stroke::new(2.0, ORANGE)
        } else {
            Stroke::new(1.0, Color32::from_rgb(200, 204, 212))
        };
        let (rect, resp) = ui.allocate_exact_size(Vec2::new(72.0, 62.0), Sense::click());
        let p = ui.painter();
        p.rect(rect, 12.0, fill, stroke);
        let center = Pos2::new(rect.center().x, rect.top() + 23.0);

        if let Some(tex) = self.badge_tex.get(b.id) {
            let tint = if unlocked { Color32::WHITE } else { Color32::from_white_alpha(80) };
            p.image(
                tex.id(),
                Rect::from_center_size(center, Vec2::splat(30.0)),
                Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                tint,
            );
        } else {
            let col = if unlocked {
                Color32::from_rgb(b.color[0], b.color[1], b.color[2])
            } else {
                Color32::from_rgb(150, 155, 165)
            };
            p.circle_filled(center, 14.0, col);
            p.text(
                center,
                Align2::CENTER_CENTER,
                b.short_label,
                egui::FontId::proportional(10.0),
                if unlocked { INK } else { Color32::WHITE },
            );
        }
        p.text(
            Pos2::new(rect.center().x, rect.bottom() - 10.0),
            Align2::CENTER_CENTER,
            b.name,
            egui::FontId::proportional(8.5),
            if unlocked { INK } else { MUTED },
        );
        resp.on_hover_text(b.rule)
    }

    fn draw_leaderboard_view(&mut self, ui: &mut egui::Ui) {
        Frame::none()
            .fill(CARD_WHITE)
            .rounding(Rounding::same(22.0))
            .inner_margin(Margin::symmetric(14.0, 14.0))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("SIRA").size(12.0).strong().color(MUTED));
                    ui.add_space(18.0);
                    ui.label(RichText::new("OYUNCU").size(12.0).strong().color(MUTED));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(RichText::new("ELO").size(12.0).strong().color(MUTED));
                    });
                });
                ui.separator();

                ScrollArea::vertical().max_height(460.0).show(ui, |ui| {
                    for (i, e) in self.lb_entries.iter().enumerate() {
                        let row_fill = if i == 0 {
                            Color32::from_rgb(255, 248, 220)
                        } else if i % 2 == 1 {
                            SURFACE_SOFT
                        } else {
                            CARD_WHITE
                        };
                        Frame::none()
                            .fill(row_fill)
                            .rounding(Rounding::same(10.0))
                            .inner_margin(Margin::symmetric(10.0, 7.0))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.allocate_ui(Vec2::new(34.0, 22.0), |ui| {
                                        ui.label(RichText::new(format!("#{}", i + 1)).size(14.0).strong().color(INK));
                                    });
                                    let (g_resp, painter) = ui.allocate_painter(Vec2::splat(26.0), Sense::hover());
                                    draw_faceit_gauge(&painter, g_resp.rect.center(), 11.5, e.elo);
                                    ui.label(RichText::new(&e.name).size(14.0).strong().color(INK));
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        ui.label(RichText::new(format!("{}", e.elo)).size(15.0).strong().color(INK));
                                    });
                                });
                            });
                        ui.add_space(4.0);
                    }
                });

                ui.separator();
                ui.horizontal(|ui| {
                    ui.label(RichText::new(&self.lb_status).size(11.0).color(MUTED));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if pill_btn(ui, "↻ Yenile", SURFACE_SOFT, INK, 82.0).clicked() {
                            self.spawn_fetch_lb();
                        }
                        if pill_btn(ui, "↑ Gönder", BLUE_BTN, Color32::WHITE, 82.0).clicked() {
                            self.spawn_push_score();
                        }
                    });
                });
            });
    }

    fn draw_menu_view(&mut self, ui: &mut egui::Ui) {
        ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            Frame::none()
                .fill(CARD_WHITE)
                .rounding(Rounding::same(28.0))
                .inner_margin(Margin::symmetric(14.0, 16.0))
                .show(ui, |ui| {
                    // Sekmeler
                    let tab_w = (ui.available_width() - 18.0) / 4.0;
                    ui.horizontal(|ui| {
                        for (tab, label) in [
                            (MenuTab::Mod, "Mod"),
                            (MenuTab::AddQuestion, "+ Soru"),
                            (MenuTab::Json, "JSON"),
                            (MenuTab::Elo, "Elo"),
                        ] {
                            let active = self.menu_tab == tab;
                            let fill = if active { INK } else { SURFACE_SOFT };
                            let col = if active { Color32::WHITE } else { INK };
                            if pill_btn(ui, label, fill, col, tab_w).clicked() {
                                self.menu_tab = tab;
                            }
                        }
                    });
                    ui.add_space(12.0);

                    match self.menu_tab {
                        MenuTab::Mod => self.draw_tab_mod(ui),
                        MenuTab::AddQuestion => self.draw_tab_editor(ui),
                        MenuTab::Json => self.draw_tab_json(ui),
                        MenuTab::Elo => self.draw_tab_elo(ui),
                    }
                });
        });
    }

    fn draw_tab_mod(&mut self, ui: &mut egui::Ui) {
        let src_label = if self.using_custom_base {
            format!("Özel JSON ({} temel + {} kullanıcı)", self.base_items.len(), self.user_items.len())
        } else {
            format!("Gömülü Müfredat ({} temel + {} kullanıcı)", self.base_items.len(), self.user_items.len())
        };
        grey_card(ui, |ui| {
            ui.label(RichText::new("Kaynak & Havuz").size(12.0).strong().color(MUTED));
            ui.label(RichText::new(src_label).size(13.0).strong().color(BLUE_BTN));
        });
        ui.add_space(8.0);

        grey_card(ui, |ui| {
            ui.label(RichText::new("Kategori / Mod").size(12.0).strong().color(MUTED));
            ui.add_space(4.0);
            let cats = self.categories();
            ui.horizontal_wrapped(|ui| {
                for c in cats {
                    let active = !self.review_wrong_only && self.selected_cat == c;
                    let fill = if active { BLUE_BTN } else { CARD_WHITE };
                    let tc = if active { Color32::WHITE } else { INK };
                    if ui
                        .add(
                            egui::Button::new(RichText::new(&c).size(11.5).strong().color(tc))
                                .fill(fill)
                                .rounding(Rounding::same(999.0)),
                        )
                        .clicked()
                    {
                        self.review_wrong_only = false;
                        self.selected_cat = c;
                    }
                }
            });
        });
        ui.add_space(8.0);

        grey_card(ui, |ui| {
            ui.label(RichText::new("Kelime Yönü").size(12.0).strong().color(MUTED));
            let w3 = (ui.available_width() - 12.0) / 3.0;
            ui.horizontal(|ui| {
                for (d, lbl) in [(WordDir::EnTr, "EN → TR"), (WordDir::TrEn, "TR → EN"), (WordDir::Mix, "Karışık")] {
                    let active = self.selected_dir == d;
                    if pill_btn(ui, lbl, if active { INK } else { CARD_WHITE }, if active { Color32::WHITE } else { INK }, w3).clicked() {
                        self.selected_dir = d;
                    }
                }
            });
            ui.add_space(6.0);
            ui.label(RichText::new("Süre Modu").size(12.0).strong().color(MUTED));
            let w2 = (ui.available_width() - 8.0) / 2.0;
            ui.horizontal(|ui| {
                if pill_btn(ui, "Rahat Mod", if self.timer_secs == 0 { INK } else { CARD_WHITE }, if self.timer_secs == 0 { Color32::WHITE } else { INK }, w2).clicked() {
                    self.timer_secs = 0;
                }
                if pill_btn(ui, "15 sn Süreli", if self.timer_secs == 15 { ORANGE } else { CARD_WHITE }, if self.timer_secs == 15 { Color32::WHITE } else { INK }, w2).clicked() {
                    self.timer_secs = 15;
                }
            });
        });
        ui.add_space(10.0);

        let wrong_cnt = self.profile.wrong_ids.len();
        let rw_btn = ui.add_enabled(
            wrong_cnt > 0,
            egui::Button::new(
                RichText::new(format!("Yanlışlarımı Tekrar Et ({wrong_cnt})"))
                    .size(13.5)
                    .strong()
                    .color(Color32::WHITE),
            )
            .fill(ORANGE)
            .rounding(Rounding::same(16.0))
            .min_size(Vec2::new(ui.available_width(), 44.0)),
        );
        if rw_btn.clicked() {
            self.review_wrong_only = true;
            self.view = View::Quiz;
            self.next_question();
        }
        ui.add_space(6.0);
        if pill_btn(ui, "Oyuna Dön & Çöz", GREEN_BTN, Color32::WHITE, ui.available_width()).clicked() {
            self.view = View::Quiz;
            self.next_question();
        }
    }

    fn draw_tab_editor(&mut self, ui: &mut egui::Ui) {
        let mut save_clicked = false;
        let mut delete_idx: Option<usize> = None;

        grey_card(ui, |ui| {
            let heading = if self.editing_id.is_some() { "Soruyu Düzenle" } else { "Yeni Soru Ekle" };
            ui.label(RichText::new(heading).size(13.0).strong().color(INK));
            let w2 = (ui.available_width() - 8.0) / 2.0;
            ui.horizontal(|ui| {
                if pill_btn(ui, "Kelime (EN ↔ TR)", if self.editor_mode == EditorMode::Pair { INK } else { CARD_WHITE }, if self.editor_mode == EditorMode::Pair { Color32::WHITE } else { INK }, w2).clicked() {
                    self.editor_mode = EditorMode::Pair;
                }
                if pill_btn(ui, "Çoktan Seçmeli", if self.editor_mode == EditorMode::Mcq { INK } else { CARD_WHITE }, if self.editor_mode == EditorMode::Mcq { Color32::WHITE } else { INK }, w2).clicked() {
                    self.editor_mode = EditorMode::Mcq;
                }
            });
            ui.add_space(6.0);

            match self.editor_mode {
                EditorMode::Pair => {
                    ui.label(RichText::new("İngilizce Kelime *").size(11.0).color(MUTED));
                    ui.text_edit_singleline(&mut self.ed_en);
                    ui.label(RichText::new("Türkçe Anlamı *").size(11.0).color(MUTED));
                    ui.text_edit_singleline(&mut self.ed_tr);
                    ui.label(RichText::new("Alt Başlık (opsiyonel)").size(11.0).color(MUTED));
                    ui.text_edit_singleline(&mut self.ed_sub);
                }
                EditorMode::Mcq => {
                    ui.label(RichText::new("Soru Metni *").size(11.0).color(MUTED));
                    ui.text_edit_multiline(&mut self.ed_mcq_q);
                    for (i, lbl) in ["A şıkkı *", "B şıkkı *", "C şıkkı", "D şıkkı"].iter().enumerate() {
                        ui.label(RichText::new(*lbl).size(11.0).color(MUTED));
                        ui.text_edit_singleline(&mut self.ed_opts[i]);
                    }
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Doğru Şık:").size(11.0).color(MUTED));
                        for (i, ch) in ["A", "B", "C", "D"].iter().enumerate() {
                            let active = self.ed_ans == i;
                            if ui
                                .add(
                                    egui::Button::new(RichText::new(*ch).strong().color(if active { Color32::WHITE } else { INK }))
                                        .fill(if active { GREEN_BTN } else { CARD_WHITE })
                                        .min_size(Vec2::new(34.0, 26.0)),
                                )
                                .clicked()
                            {
                                self.ed_ans = i;
                            }
                        }
                    });
                }
            }

            ui.label(RichText::new("Kategori").size(11.0).color(MUTED));
            ui.text_edit_singleline(&mut self.ed_cat);

            ui.label(RichText::new("Zorluk (CEFR)").size(11.0).color(MUTED));
            egui::ComboBox::from_id_salt("ed_cefr_combo")
                .selected_text(&self.ed_cefr)
                .show_ui(ui, |ui| {
                    for lvl in ["A1", "A2", "B1", "B2", "YDT", "C1", "C2"] {
                        ui.selectable_value(&mut self.ed_cefr, lvl.to_string(), format!("{lvl} ({})", cefr_rating(lvl)));
                    }
                });

            ui.label(RichText::new("İpucu / Örnek Cümle").size(11.0).color(MUTED));
            ui.text_edit_singleline(&mut self.ed_hint);

            ui.add_space(6.0);
            if pill_btn(ui, "Soruyu Kaydet", GREEN_BTN, Color32::WHITE, ui.available_width()).clicked() {
                save_clicked = true;
            }
        });

        if save_clicked {
            self.save_editor_question();
        }

        ui.add_space(8.0);
        grey_card(ui, |ui| {
            ui.label(RichText::new(format!("Eklediklerin ({})", self.user_items.len())).size(12.5).strong().color(INK));
            for (i, it) in self.user_items.iter().enumerate() {
                let title = if it.kind == "mcq" {
                    format!("[TEST] {}", it.question)
                } else {
                    format!("{} → {}", it.en, it.tr)
                };
                ui.horizontal(|ui| {
                    ui.label(RichText::new(title).size(12.0).color(INK));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.small_button("Sil").clicked() {
                            delete_idx = Some(i);
                        }
                    });
                });
            }
        });

        if let Some(i) = delete_idx {
            self.user_items.remove(i);
            save_user_questions(&self.user_items);
            self.rebuild_pool();
            self.show_toast("Soru silindi.");
        }
    }

    fn save_editor_question(&mut self) {
        let cat = if self.ed_cat.trim().is_empty() { "Özel".into() } else { self.ed_cat.trim().to_string() };
        let cefr = self.ed_cefr.clone();
        let rating = cefr_rating(&cefr);

        let item = match self.editor_mode {
            EditorMode::Pair => {
                if self.ed_en.trim().is_empty() || self.ed_tr.trim().is_empty() {
                    self.show_toast("İngilizce ve Türkçe alanları zorunludur.");
                    return;
                }
                QuestionItem {
                    id: format!("pair_u_{}", self.ed_en.trim().to_lowercase().replace(' ', "_")),
                    kind: "pair".into(),
                    en: self.ed_en.trim().into(),
                    tr: self.ed_tr.trim().into(),
                    sub: self.ed_sub.trim().into(),
                    cat,
                    cefr,
                    rating,
                    ex: self.ed_hint.trim().into(),
                    question: String::new(),
                    options: Vec::new(),
                    answer_idx: 0,
                    is_user: true,
                }
            }
            EditorMode::Mcq => {
                let opts: Vec<String> = self.ed_opts.iter().map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
                if self.ed_mcq_q.trim().is_empty() || opts.len() < 2 {
                    self.show_toast("Soru metni ve en az 2 şık girin.");
                    return;
                }
                QuestionItem {
                    id: format!("mcq_u_{}", self.user_items.len() + 1),
                    kind: "mcq".into(),
                    en: String::new(),
                    tr: String::new(),
                    sub: String::new(),
                    cat,
                    cefr,
                    rating,
                    ex: self.ed_hint.trim().into(),
                    question: self.ed_mcq_q.trim().into(),
                    answer_idx: self.ed_ans.min(opts.len() - 1),
                    options: opts,
                    is_user: true,
                }
            }
        };

        self.user_items.insert(0, item);
        save_user_questions(&self.user_items);
        self.rebuild_pool();
        self.ed_en.clear();
        self.ed_tr.clear();
        self.ed_sub.clear();
        self.ed_mcq_q.clear();
        self.ed_opts = [String::new(), String::new(), String::new(), String::new()];
        self.ed_hint.clear();
        self.show_toast("Soru havuza eklendi!");
    }

    fn draw_tab_json(&mut self, ui: &mut egui::Ui) {
        grey_card(ui, |ui| {
            ui.label(RichText::new("JSON Metni Yapıştır").size(12.5).strong().color(INK));
            ui.add(
                egui::TextEdit::multiline(&mut self.json_paste)
                    .desired_rows(5)
                    .desired_width(f32::INFINITY)
                    .hint_text(r#"[{"en":"resilient","tr":"dayanıklı","sub":"STRONG","seviye":"C1"}]"#),
            );
            ui.add_space(6.0);
            let w2 = (ui.available_width() - 8.0) / 2.0;
            ui.horizontal(|ui| {
                if pill_btn(ui, "Metinden Ekle", GREEN_BTN, Color32::WHITE, w2).clicked() {
                    match parse_dataset(&self.json_paste, true) {
                        Ok(items) => {
                            let cnt = items.len();
                            self.user_items.extend(items);
                            save_user_questions(&self.user_items);
                            self.rebuild_pool();
                            self.show_toast(format!("{cnt} soru eklendi."));
                        }
                        Err(e) => self.show_toast(e),
                    }
                }
                if pill_btn(ui, "Paketi Değiştir", BLUE_BTN, Color32::WHITE, w2).clicked() {
                    match parse_dataset(&self.json_paste, false) {
                        Ok(items) => {
                            let cnt = items.len();
                            self.base_items = items;
                            self.using_custom_base = true;
                            save_custom_base(&self.base_items);
                            self.rebuild_pool();
                            self.next_question();
                            self.show_toast(format!("Temel paket değişti ({cnt} soru)."));
                        }
                        Err(e) => self.show_toast(e),
                    }
                }
            });
            if self.using_custom_base && pill_btn(ui, "Gömülü Müfredata Dön", SURFACE_SOFT, INK, ui.available_width()).clicked() {
                clear_custom_base();
                self.base_items = load_embedded_bank();
                self.using_custom_base = false;
                self.rebuild_pool();
                self.show_toast("Gömülü 2.000 soruluk müfredat yüklendi.");
            }
        });

        ui.add_space(8.0);
        grey_card(ui, |ui| {
            ui.label(RichText::new("Dışa Aktar").size(12.5).strong().color(INK));
            if pill_btn(ui, "mufredat_sorulari.json Kaydet", BLUE_BTN, Color32::WHITE, ui.available_width()).clicked() {
                match export_json_to_file(&self.all_items, "mufredat_sorulari.json") {
                    Ok(p) => self.show_toast(format!("Kaydedildi: {}", p.display())),
                    Err(e) => self.show_toast(e),
                }
            }
        });
    }

    fn draw_tab_elo(&mut self, ui: &mut egui::Ui) {
        grey_card(ui, |ui| {
            ui.label(RichText::new("FACEIT CS2 Seviyeleri & İngilizce Karşılığı").size(12.5).strong().color(INK));
            ui.label(
                RichText::new("4 şıklı soruda rastgele tahmin olasılığı %25 hesaplanır. Kolay sorudan +0/+1 gelir; 4.000+ Elo yalnızca C1/IELTS seviyesinde korunur.")
                    .size(11.5)
                    .color(MUTED),
            );
        });
        ui.add_space(8.0);
        for t in FACEIT_TIERS {
            let col = Color32::from_rgb(t.text_color[0], t.text_color[1], t.text_color[2]);
            Frame::none()
                .fill(SURFACE_SOFT)
                .rounding(Rounding::same(12.0))
                .inner_margin(Margin::symmetric(10.0, 6.0))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        let (g, painter) = ui.allocate_painter(Vec2::splat(30.0), Sense::hover());
                        draw_faceit_gauge(&painter, g.rect.center(), 13.0, t.hi);
                        ui.label(RichText::new(format!("Lv {} ({}–{})", t.lv, t.lo, t.hi)).size(12.5).strong().color(col));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.label(RichText::new(t.cefr).size(11.5).color(INK));
                        });
                    });
                });
            ui.add_space(4.0);
        }
    }

    fn draw_welcome_modal(&mut self, ctx: &egui::Context) {
        let screen = ctx.screen_rect();
        egui::Area::new(egui::Id::new("welcome_modal"))
            .order(Order::Foreground)
            .fixed_pos(Pos2::ZERO)
            .show(ctx, |ui| {
                ui.painter().rect_filled(screen, 0.0, Color32::from_black_alpha(190));
                let card_rect = Rect::from_center_size(screen.center(), Vec2::new(screen.width().min(370.0) - 24.0, 290.0));
                ui.allocate_ui_at_rect(card_rect, |ui| {
                    Frame::none()
                        .fill(CARD_WHITE)
                        .rounding(Rounding::same(24.0))
                        .inner_margin(Margin::symmetric(20.0, 20.0))
                        .show(ui, |ui| {
                            ui.vertical_centered(|ui| {
                                ui.label(RichText::new("Hoş Geldin!").size(22.0).strong().color(INK));
                                ui.label(RichText::new("Devam etmek için doğum yılını ve görünen adını gir.").size(12.0).color(MUTED));
                            });
                            ui.add_space(10.0);
                            ui.label(RichText::new("Doğum Yılı * (1950–2020)").size(11.5).strong().color(INK));
                            ui.add(egui::TextEdit::singleline(&mut self.welcome_birth).hint_text("Örn: 2008").desired_width(f32::INFINITY).char_limit(4));
                            ui.add_space(6.0);
                            ui.label(RichText::new("Görünen İsim *").size(11.5).strong().color(INK));
                            let nr = ui.add(egui::TextEdit::singleline(&mut self.welcome_name).hint_text("Örn: AKİF").desired_width(f32::INFINITY).char_limit(20));
                            if nr.changed() {
                                self.welcome_name = self.welcome_name.to_uppercase();
                            }
                            if !self.welcome_err.is_empty() {
                                ui.add_space(4.0);
                                ui.label(RichText::new(&self.welcome_err).size(11.5).color(RED_BTN));
                            }
                            ui.add_space(12.0);
                            if pill_btn(ui, "Kaydet ve Başla", GREEN_BTN, Color32::WHITE, ui.available_width()).clicked() {
                                if !is_valid_birth_year(&self.welcome_birth) {
                                    self.welcome_err = "Geçerli 4 haneli doğum yılı gir (1950–2020).".into();
                                } else if self.welcome_name.trim().is_empty() {
                                    self.welcome_err = "Lütfen görünen ismini yaz.".into();
                                } else {
                                    self.profile.birth = self.welcome_birth.trim().to_string();
                                    self.profile.name = self.welcome_name.trim().to_uppercase();
                                    save_profile(&self.profile);
                                    self.welcome_err.clear();
                                    self.show_welcome = false;
                                }
                            }
                        });
                });
            });
    }

    fn draw_reset_modal(&mut self, ctx: &egui::Context) {
        let screen = ctx.screen_rect();
        egui::Area::new(egui::Id::new("reset_modal"))
            .order(Order::Foreground)
            .fixed_pos(Pos2::ZERO)
            .show(ctx, |ui| {
                ui.painter().rect_filled(screen, 0.0, Color32::from_black_alpha(190));
                let card_rect = Rect::from_center_size(screen.center(), Vec2::new(screen.width().min(360.0) - 24.0, 190.0));
                ui.allocate_ui_at_rect(card_rect, |ui| {
                    Frame::none()
                        .fill(CARD_WHITE)
                        .rounding(Rounding::same(24.0))
                        .inner_margin(Margin::symmetric(18.0, 18.0))
                        .show(ui, |ui| {
                            ui.vertical_centered(|ui| {
                                ui.label(RichText::new("Skorlar sıfırlansın mı?").size(18.0).strong().color(INK));
                                ui.add_space(6.0);
                                ui.label(RichText::new("Elo puanın 1000 (Lv 4) değerine döner; doğru/yanlış ve yanlış listesi temizlenir. Eklediğin sorular korunur.").size(12.0).color(MUTED));
                            });
                            ui.add_space(12.0);
                            let w2 = (ui.available_width() - 8.0) / 2.0;
                            ui.horizontal(|ui| {
                                if pill_btn(ui, "Vazgeç", SURFACE_SOFT, INK, w2).clicked() {
                                    self.show_reset_modal = false;
                                }
                                if pill_btn(ui, "Sıfırla", RED_BTN, Color32::WHITE, w2).clicked() {
                                    let keep_name = self.profile.name.clone();
                                    let keep_birth = self.profile.birth.clone();
                                    self.profile = Profile {
                                        name: keep_name,
                                        birth: keep_birth,
                                        ..Default::default()
                                    };
                                    save_profile(&self.profile);
                                    self.show_reset_modal = false;
                                    self.next_question();
                                    self.show_toast("Skorlar sıfırlandı.");
                                }
                            });
                        });
                });
            });
    }
}

impl eframe::App for QuizApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll_net();

        if self.session_tick.elapsed() >= Duration::from_secs(1) {
            let secs = self.session_tick.elapsed().as_secs();
            self.session_tick = Instant::now();
            self.profile.play_sec += secs;
            if self.profile.play_sec % 15 == 0 {
                save_profile(&self.profile);
            }
        }

        let screen = ctx.screen_rect();
        egui::CentralPanel::default()
            .frame(Frame::none().fill(BG_DARK))
            .show(ctx, |ui| {
                self.draw_background(ui, screen);

                let content_w = screen.width().min(440.0) - 24.0;
                let left_pad = ((screen.width() - content_w) / 2.0).max(12.0);
                let col_rect = Rect::from_min_max(
                    Pos2::new(left_pad, screen.top() + 14.0),
                    Pos2::new(left_pad + content_w, screen.bottom() - 14.0),
                );
                ui.allocate_ui_at_rect(col_rect, |ui| {
                    self.draw_topbar(ui);
                    ui.add_space(12.0);
                    match self.view {
                        View::Quiz => self.draw_quiz_view(ui, ctx),
                        View::Settings => self.draw_settings_view(ui),
                        View::Menu => self.draw_menu_view(ui),
                        View::Leaderboard => self.draw_leaderboard_view(ui),
                    }
                });
            });

        if self.show_welcome {
            self.draw_welcome_modal(ctx);
        } else if self.show_reset_modal {
            self.draw_reset_modal(ctx);
        }

        if let Some((msg, at)) = &self.toast {
            if at.elapsed() < Duration::from_secs(3) {
                egui::Area::new(egui::Id::new("toast"))
                    .order(Order::Tooltip)
                    .anchor(Align2::CENTER_BOTTOM, Vec2::new(0.0, -24.0))
                    .show(ctx, |ui| {
                        Frame::none()
                            .fill(Color32::from_rgba_unmultiplied(15, 17, 21, 235))
                            .rounding(Rounding::same(999.0))
                            .inner_margin(Margin::symmetric(16.0, 9.0))
                            .show(ui, |ui| {
                                ui.label(RichText::new(msg).size(12.5).strong().color(Color32::WHITE));
                            });
                    });
                ctx.request_repaint_after(Duration::from_millis(200));
            } else {
                self.toast = None;
            }
        }
    }
}

fn draw_faceit_gauge(painter: &egui::Painter, center: Pos2, r: f32, elo: i32) {
    let info = get_faceit_info(elo);
    let col = Color32::from_rgb(info.tier.color[0], info.tier.color[1], info.tier.color[2]);
    painter.circle_filled(center, r + 3.0, Color32::from_rgb(31, 33, 37));

    let start_deg = 130.0_f32;
    let total_deg = 280.0_f32;
    let steps = 28;
    let bg_pts: Vec<Pos2> = (0..=steps)
        .map(|i| {
            let a = (start_deg + total_deg * (i as f32 / steps as f32)).to_radians();
            Pos2::new(center.x + r * a.cos(), center.y + r * a.sin())
        })
        .collect();
    painter.add(Shape::line(bg_pts, Stroke::new(3.6, Color32::from_rgb(60, 64, 72))));

    let active_steps = ((steps as f32) * info.pct).round().max(2.0) as usize;
    let fg_pts: Vec<Pos2> = (0..=active_steps)
        .map(|i| {
            let a = (start_deg + total_deg * (i as f32 / steps as f32)).to_radians();
            Pos2::new(center.x + r * a.cos(), center.y + r * a.sin())
        })
        .collect();
    painter.add(Shape::line(fg_pts, Stroke::new(3.8, col)));

    painter.text(
        center + Vec2::new(0.0, 0.5),
        Align2::CENTER_CENTER,
        format!("{}", info.tier.lv),
        egui::FontId::proportional(if info.tier.lv >= 10 { r * 0.72 } else { r * 0.85 }),
        col,
    );
}

fn icon_pill_button(ui: &mut egui::Ui, label: &str, size: f32) -> egui::Response {
    ui.add(
        egui::Button::new(RichText::new(label).size(size).strong().color(INK))
            .fill(Color32::TRANSPARENT)
            .rounding(Rounding::same(999.0))
            .min_size(Vec2::splat(36.0)),
    )
}

fn meta_pill(ui: &mut egui::Ui, text: &str, bg: Color32, fg: Color32) {
    Frame::none()
        .fill(bg)
        .rounding(Rounding::same(999.0))
        .inner_margin(Margin::symmetric(10.0, 4.0))
        .show(ui, |ui| {
            ui.label(RichText::new(text).size(11.0).strong().color(fg));
        });
}

fn pill_btn(ui: &mut egui::Ui, label: &str, bg: Color32, fg: Color32, width: f32) -> egui::Response {
    let btn = egui::Button::new(RichText::new(label).size(12.5).strong().color(fg))
        .fill(bg)
        .rounding(Rounding::same(14.0));
    ui.add_sized([width, 38.0], btn)
}

fn grey_card(ui: &mut egui::Ui, add_contents: impl FnOnce(&mut egui::Ui)) {
    Frame::none()
        .fill(SURFACE_GREY)
        .rounding(Rounding::same(18.0))
        .inner_margin(Margin::symmetric(12.0, 12.0))
        .show(ui, add_contents);
}

fn toggle_row(ui: &mut egui::Ui, label: &str, val: &mut bool) -> bool {
    let mut toggled = false;
    ui.horizontal(|ui| {
        ui.label(RichText::new(label).size(13.0).strong().color(INK));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let (rect, resp) = ui.allocate_exact_size(Vec2::new(48.0, 26.0), Sense::click());
            if resp.clicked() {
                *val = !*val;
                toggled = true;
            }
            let bg = if *val { SWITCH_ON } else { Color32::from_rgb(180, 186, 196) };
            ui.painter().rect_filled(rect, 13.0, bg);
            let knob_x = if *val { rect.right() - 13.0 } else { rect.left() + 13.0 };
            ui.painter().circle_filled(Pos2::new(knob_x, rect.center().y), 10.0, Color32::WHITE);
        });
    });
    ui.add_space(4.0);
    toggled
}

fn try_load_texture(ctx: &egui::Context, name: &str, path: &str) -> Option<TextureHandle> {
    let bytes = std::fs::read(path).ok()?;
    let img = image::load_from_memory(&bytes).ok()?.to_rgba8();
    let size = [img.width() as usize, img.height() as usize];
    let color_img = egui::ColorImage::from_rgba_unmultiplied(size, img.as_raw());
    Some(ctx.load_texture(name, color_img, TextureOptions::LINEAR))
}

/// Pardus/Debian ve Windows üzerinde Türkçe karakterleri (ğ, ş, ı, İ, ö, ü, ç) ve → okunu eksiksiz göstermek için sistem fontu ekler.
fn install_turkish_fonts(ctx: &egui::Context) {
    let candidates = [
        "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
        "/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf",
        "/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf",
        r"C:\Windows\Fonts\segoeui.ttf",
        r"C:\Windows\Fonts\arial.ttf",
    ];
    for p in candidates {
        if Path::new(p).exists() {
            if let Ok(bytes) = std::fs::read(p) {
                let mut fonts = FontDefinitions::default();
                fonts
                    .font_data
                    .insert("sys_tr".to_owned(), FontData::from_owned(bytes));
                fonts
                    .families
                    .entry(FontFamily::Proportional)
                    .or_default()
                    .insert(0, "sys_tr".to_owned());
                fonts
                    .families
                    .entry(FontFamily::Monospace)
                    .or_default()
                    .push("sys_tr".to_owned());
                ctx.set_fonts(fonts);
                break;
            }
        }
    }
}
