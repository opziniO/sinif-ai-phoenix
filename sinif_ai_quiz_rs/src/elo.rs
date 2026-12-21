#[derive(Debug, Clone, Copy)]
pub struct FaceitTier {
    pub lv: u8,
    pub lo: i32,
    pub hi: i32,
    pub color: [u8; 3],
    pub text_color: [u8; 3],
    pub cefr: &'static str,
}

pub const FACEIT_TIERS: &[FaceitTier] = &[
    FaceitTier { lv: 1,  lo: 100,  hi: 500,  color: [229, 231, 235], text_color: [75, 85, 99],  cefr: "A1 Başlangıç" },
    FaceitTier { lv: 2,  lo: 501,  hi: 750,  color: [28, 228, 0],    text_color: [21, 163, 0],  cefr: "A1–A2" },
    FaceitTier { lv: 3,  lo: 751,  hi: 900,  color: [28, 228, 0],    text_color: [21, 163, 0],  cefr: "A2 Temel" },
    FaceitTier { lv: 4,  lo: 901,  hi: 1050, color: [255, 200, 0],   text_color: [217, 155, 0], cefr: "A2+ (Başlangıç)" },
    FaceitTier { lv: 5,  lo: 1051, hi: 1200, color: [255, 200, 0],   text_color: [217, 155, 0], cefr: "B1 Giriş" },
    FaceitTier { lv: 6,  lo: 1201, hi: 1350, color: [255, 200, 0],   text_color: [217, 155, 0], cefr: "B1 Orta" },
    FaceitTier { lv: 7,  lo: 1351, hi: 1530, color: [255, 200, 0],   text_color: [217, 155, 0], cefr: "B1+ Sağlam" },
    FaceitTier { lv: 8,  lo: 1531, hi: 1750, color: [255, 99, 9],    text_color: [234, 88, 12], cefr: "B2 Giriş" },
    FaceitTier { lv: 9,  lo: 1751, hi: 2000, color: [255, 99, 9],    text_color: [234, 88, 12], cefr: "B2 Orta–İleri" },
    FaceitTier { lv: 10, lo: 2001, hi: 4000, color: [254, 31, 0],    text_color: [220, 28, 0],  cefr: "B2+ / YDT · 4000+ = IELTS C1" },
];

#[derive(Debug, Clone, Copy)]
pub struct FaceitInfo {
    pub tier: FaceitTier,
    pub pct: f32,
    pub elo: i32,
}

pub fn cefr_rating(cefr: &str) -> i32 {
    match cefr.trim().to_uppercase().as_str() {
        "A1" => 700,
        "A2" => 1050,
        "B1" => 1450,
        "B2" => 2050,
        "YDT" => 2500,
        "C1" | "IELTS" => 3950,
        "C2" => 4300,
        _ => 1450,
    }
}

pub fn infer_cefr(cat: &str, existing: &str) -> String {
    let e = existing.trim().to_uppercase();
    if matches!(e.as_str(), "A1" | "A2" | "B1" | "B2" | "YDT" | "C1" | "IELTS" | "C2") {
        return if e == "IELTS" { "C1".to_string() } else { e };
    }
    let c = cat.to_uppercase();
    if c.contains("C2") || c.contains("MASTERY") {
        "C2".into()
    } else if c.contains("C1") || c.contains("IELTS") {
        "C1".into()
    } else if c.contains("YDT") {
        "YDT".into()
    } else if c.contains("B2") {
        "B2".into()
    } else if c.contains("A1") {
        "A1".into()
    } else if c.contains("TEMEL") || c.contains("A2") {
        "A2".into()
    } else {
        "B1".into()
    }
}

pub fn get_faceit_info(elo: i32) -> FaceitInfo {
    let val = elo.max(100);
    for t in FACEIT_TIERS {
        if val <= t.hi || t.lv == 10 {
            let pct = if t.lv == 10 {
                ((val - 2001) as f32 / (4000 - 2001) as f32).clamp(0.06, 1.0)
            } else {
                ((val - t.lo) as f32 / (t.hi - t.lo).max(1) as f32).clamp(0.04, 1.0)
            };
            return FaceitInfo { tier: *t, pct, elo: val };
        }
    }
    FaceitInfo { tier: FACEIT_TIERS[9], pct: 1.0, elo: val }
}

/// 4 şıklı (%25 rastgele tahmin tabanlı) sert Elo hesabı.
/// index.html içindeki calcEloDelta ile birebir aynıdır.
pub fn calc_elo_delta(player_elo: i32, q_elo: i32, correct: bool, timed: bool) -> (i32, i32) {
    let exp = 0.25 + 0.75 / (1.0 + 10_f64.powf((q_elo - player_elo) as f64 / 600.0));
    let k: f64 = if player_elo >= 4000 {
        12.0
    } else if player_elo >= 3000 {
        14.0
    } else if player_elo >= 2001 {
        16.0
    } else if player_elo >= 1530 {
        20.0
    } else {
        24.0
    };

    let mut raw = k * ((if correct { 1.0 } else { 0.0 }) - exp);
    if correct && timed {
        raw *= 1.12;
    }
    let mut delta = raw.round() as i32;
    if correct {
        if player_elo - q_elo > 950 {
            delta = 0;
        } else {
            let floor = if player_elo - q_elo <= 600 { 1 } else { 0 };
            delta = delta.max(floor);
        }
    } else {
        delta = delta.min(-4);
    }
    let next = (player_elo + delta).max(100);
    (next - player_elo, next)
}
