use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum View {
    Quiz,
    Settings,
    Menu,
    Leaderboard,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MenuTab {
    Mod,
    AddQuestion,
    Json,
    Elo,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum WordDir {
    EnTr,
    TrEn,
    Mix,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditorMode {
    Pair,
    Mcq,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QuestionItem {
    #[serde(default)]
    pub id: String,
    #[serde(default = "default_kind")]
    pub kind: String, // "pair" | "mcq"
    #[serde(default)]
    pub en: String,
    #[serde(default)]
    pub tr: String,
    #[serde(default)]
    pub sub: String,
    #[serde(default = "default_cat")]
    pub cat: String,
    #[serde(default = "default_cefr", alias = "seviye")]
    pub cefr: String,
    #[serde(default)]
    pub rating: i32,
    #[serde(default, alias = "ornek")]
    pub ex: String,
    // MCQ fields
    #[serde(default)]
    pub question: String,
    #[serde(default)]
    pub options: Vec<String>,
    #[serde(default, rename = "answerIdx")]
    pub answer_idx: usize,
    #[serde(skip)]
    pub is_user: bool,
}

fn default_kind() -> String {
    "pair".to_string()
}
fn default_cat() -> String {
    "Genel".to_string()
}
fn default_cefr() -> String {
    "B1".to_string()
}

#[derive(Debug, Clone)]
pub struct QuizOption {
    pub text: String,
    pub correct: bool,
}

#[derive(Debug, Clone)]
pub struct ActiveQuestion {
    pub item: QuestionItem,
    pub dir_label: String,
    pub prompt: String,
    pub sub: String,
    pub options: Vec<QuizOption>,
    pub hint: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Profile {
    pub name: String,
    pub birth: String,
    pub badge: String,
    pub notif: bool,
    pub sound: bool,
    pub auto_update: bool,
    pub elo: i32,
    pub elo_peak: i32,
    pub correct: u32,
    pub wrong: u32,
    pub streak: u32,
    pub best_streak: u32,
    pub timed_wins: u32,
    pub played_timed: bool,
    pub best_rank: u32,
    pub ever_top1: bool,
    pub play_sec: u64,
    pub wrong_ids: Vec<String>,
    pub humour_mastered: bool,
}

impl Default for Profile {
    fn default() -> Self {
        Self {
            name: String::new(),
            birth: String::new(),
            badge: "y2026".to_string(),
            notif: true,
            sound: true,
            auto_update: true,
            elo: 1000,
            elo_peak: 1000,
            correct: 0,
            wrong: 0,
            streak: 0,
            best_streak: 0,
            timed_wins: 0,
            played_timed: false,
            best_rank: 0,
            ever_top1: false,
            play_sec: 0,
            wrong_ids: Vec::new(),
            humour_mastered: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LeaderboardEntry {
    pub uid: String,
    pub name: String,
    pub elo: i32,
    pub badge: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct FirebaseAuthState {
    pub uid: String,
    pub id_token: String,
    pub refresh_token: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FirebaseConfig {
    pub api_key: String,
    pub project_id: String,
    pub collection: String,
    pub version_url: String,
}

impl Default for FirebaseConfig {
    fn default() -> Self {
        Self {
            api_key: String::new(),
            project_id: "sinif-ai".to_string(),
            collection: "leaderboard".to_string(),
            version_url: String::new(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct BadgeDef {
    pub id: &'static str,
    pub name: &'static str,
    pub rule: &'static str,
    pub img: &'static str,
    pub alt_img: &'static str,
    pub color: [u8; 3],
    pub short_label: &'static str,
}

pub const BADGES: &[BadgeDef] = &[
    BadgeDef {
        id: "schooler",
        name: "SCHOOLER",
        rule: "FACEIT Lv 3 veya daha az (dinamik)",
        img: "assets/badges/7.png",
        alt_img: "",
        color: [29, 168, 242],
        short_label: "SCH",
    },
    BadgeDef {
        id: "lv5",
        name: "TOP 4",
        rule: "Sıralamada Top 4'e gir (1–4. sıra)",
        img: "assets/badges/5.png",
        alt_img: "",
        color: [225, 29, 72],
        short_label: "T4",
    },
    BadgeDef {
        id: "lv10",
        name: "TOP 1",
        rule: "Sıralamada 1 kez Top 1 ol",
        img: "assets/badges/4.png",
        alt_img: "assets/badges/4_2.png",
        color: [234, 179, 8],
        short_label: "T1",
    },
    BadgeDef {
        id: "streak25",
        name: "TOP 7",
        rule: "Sıralamada Top 7 ve üstüne çık (1–7. sıra)",
        img: "assets/badges/3.png",
        alt_img: "assets/badges/3_2.png",
        color: [239, 68, 68],
        short_label: "T7",
    },
    BadgeDef {
        id: "y2026",
        name: "2026",
        rule: "Tüm oyunculara verilir",
        img: "assets/badges/1.png",
        alt_img: "assets/badges/1_2.png",
        color: [134, 239, 172],
        short_label: "26",
    },
    BadgeDef {
        id: "timed",
        name: "SÜREYE KARŞI",
        rule: "Süre aktifken oyna",
        img: "assets/badges/2.png",
        alt_img: "assets/badges/2_2.png",
        color: [34, 197, 94],
        short_label: "15s",
    },
    BadgeDef {
        id: "m1000",
        name: "1.000 SORU",
        rule: "1.000 soru çöz",
        img: "assets/badges/6.png",
        alt_img: "",
        color: [220, 38, 38],
        short_label: "1K",
    },
    BadgeDef {
        id: "c1",
        name: "C1 4K",
        rule: "4.000+ Elo (IELTS C1)",
        img: "",
        alt_img: "",
        color: [254, 31, 0],
        short_label: "4K",
    },
];

pub fn is_badge_unlocked(badge_id: &str, p: &Profile, lv: u8) -> bool {
    match badge_id {
        "schooler" => lv <= 3,
        "lv5" => p.best_rank > 0 && p.best_rank <= 4,
        "lv10" => p.ever_top1 || p.best_rank == 1,
        "streak25" => p.best_rank > 0 && p.best_rank <= 7,
        "y2026" => true,
        "timed" => p.played_timed || p.timed_wins > 0,
        "m1000" => (p.correct + p.wrong) >= 1000,
        "c1" => p.elo_peak >= 4000,
        _ => false,
    }
}

pub fn get_active_badge(p: &Profile, lv: u8) -> &'static BadgeDef {
    BADGES
        .iter()
        .find(|b| b.id == p.badge && is_badge_unlocked(b.id, p, lv))
        .unwrap_or(&BADGES[4]) // y2026
}

pub fn demo_leaderboard() -> Vec<LeaderboardEntry> {
    vec![
        LeaderboardEntry { uid: "demo_1".into(), name: "RANA".into(), elo: 4326, badge: "c1".into() },
        LeaderboardEntry { uid: "demo_2".into(), name: "MERT".into(), elo: 4195, badge: "lv10".into() },
        LeaderboardEntry { uid: "demo_3".into(), name: "SELMAN".into(), elo: 4149, badge: "streak25".into() },
        LeaderboardEntry { uid: "demo_4".into(), name: "HÜSEYİN".into(), elo: 4148, badge: "y2026".into() },
        LeaderboardEntry { uid: "demo_5".into(), name: "ABDURRAHMAN".into(), elo: 4093, badge: "m1000".into() },
        LeaderboardEntry { uid: "demo_6".into(), name: "METİŞ".into(), elo: 4089, badge: "timed".into() },
        LeaderboardEntry { uid: "demo_7".into(), name: "METEHAN".into(), elo: 4082, badge: "lv5".into() },
        LeaderboardEntry { uid: "demo_8".into(), name: "PAŞA".into(), elo: 4041, badge: "schooler".into() },
    ]
}

pub fn is_valid_birth_year(s: &str) -> bool {
    let t = s.trim();
    if t.len() != 4 {
        return false;
    }
    matches!(t.parse::<i32>(), Ok(y) if (1950..=2020).contains(&y))
}
