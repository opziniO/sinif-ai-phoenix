use crate::elo::{cefr_rating, infer_cefr};
use crate::models::{FirebaseAuthState, FirebaseConfig, LeaderboardEntry, Profile, QuestionItem};
use serde::Serialize;
use std::fs;
use std::path::PathBuf;

pub const EMBEDDED_BANK_JSON: &str = include_str!("../data/mufredat_sorulari.json");

pub fn data_dir() -> PathBuf {
    #[cfg(target_os = "windows")]
    let base = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    #[cfg(not(target_os = "windows"))]
    let base = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))
        .unwrap_or_else(|| PathBuf::from("."));

    let dir = base.join("sinif_ai_quiz");
    let _ = fs::create_dir_all(&dir);
    dir
}

fn read_json<T: for<'de> serde::Deserialize<'de>>(file: &str) -> Option<T> {
    let path = data_dir().join(file);
    let content = fs::read_to_string(path).ok()?;
    serde_json::from_str(&content).ok()
}

fn write_json<T: Serialize + ?Sized>(file: &str, value: &T) -> Result<(), String> {
    let path = data_dir().join(file);
    let text = serde_json::to_string_pretty(value).map_err(|e| e.to_string())?;
    fs::write(path, text).map_err(|e| e.to_string())
}

pub fn load_profile() -> Profile {
    read_json("profile.json").unwrap_or_default()
}
pub fn save_profile(p: &Profile) {
    let _ = write_json("profile.json", p);
}

pub fn load_user_questions() -> Vec<QuestionItem> {
    let mut items: Vec<QuestionItem> = read_json("user_questions.json").unwrap_or_default();
    for it in &mut items {
        it.is_user = true;
        if it.rating <= 0 {
            it.cefr = infer_cefr(&it.cat, &it.cefr);
            it.rating = cefr_rating(&it.cefr);
        }
    }
    items
}
pub fn save_user_questions(items: &[QuestionItem]) {
    let _ = write_json("user_questions.json", items);
}

pub fn load_custom_base() -> Option<Vec<QuestionItem>> {
    read_json("custom_base.json")
}
pub fn save_custom_base(items: &[QuestionItem]) {
    let _ = write_json("custom_base.json", items);
}
pub fn clear_custom_base() {
    let _ = fs::remove_file(data_dir().join("custom_base.json"));
}

pub fn load_lb_cache() -> Vec<LeaderboardEntry> {
    read_json("leaderboard_cache.json").unwrap_or_default()
}
pub fn save_lb_cache(entries: &[LeaderboardEntry]) {
    let _ = write_json("leaderboard_cache.json", entries);
}

pub fn load_fb_auth() -> Option<FirebaseAuthState> {
    read_json("firebase_auth.json")
}
pub fn save_fb_auth(auth: &FirebaseAuthState) {
    let _ = write_json("firebase_auth.json", auth);
}

/// API anahtarını kaynak koduna gömmeden ortam değişkeni veya gitignore'lı firebase_config.json dosyasından okur.
pub fn load_firebase_config() -> FirebaseConfig {
    let mut cfg = FirebaseConfig::default();

    // 1. Yerel firebase_config.json (uygulama yanı veya kullanıcı veri klasörü)
    for path in [
        PathBuf::from("firebase_config.json"),
        data_dir().join("firebase_config.json"),
    ] {
        if let Ok(text) = fs::read_to_string(path) {
            if let Ok(file_cfg) = serde_json::from_str::<FirebaseConfig>(&text) {
                cfg = file_cfg;
                break;
            }
        }
    }

    // 2. Ortam değişkeni önceliği (CI veya yerel export)
    if let Ok(k) = std::env::var("FIREBASE_API_KEY") {
        if !k.trim().is_empty() {
            cfg.api_key = k.trim().to_string();
        }
    } else if cfg.api_key.is_empty() {
        if let Some(k) = option_env!("FIREBASE_API_KEY") {
            if !k.trim().is_empty() {
                cfg.api_key = k.trim().to_string();
            }
        }
    }
    if let Ok(pid) = std::env::var("FIREBASE_PROJECT_ID") {
        if !pid.trim().is_empty() {
            cfg.project_id = pid.trim().to_string();
        }
    }
    if let Ok(vurl) = std::env::var("SINIF_AI_VERSION_URL") {
        if !vurl.trim().is_empty() {
            cfg.version_url = vurl.trim().to_string();
        }
    }
    cfg
}

pub fn load_embedded_bank() -> Vec<QuestionItem> {
    parse_dataset(EMBEDDED_BANK_JSON, false).unwrap_or_default()
}

pub fn parse_dataset(raw: &str, is_user: bool) -> Result<Vec<QuestionItem>, String> {
    let val: serde_json::Value = serde_json::from_str(raw).map_err(|e| format!("JSON hatası: {e}"))?;
    let arr = match val {
        serde_json::Value::Array(a) => a,
        serde_json::Value::Object(map) => {
            if let Some(serde_json::Value::Array(a)) = map.get("items").or_else(|| map.get("questions")) {
                a.clone()
            } else {
                vec![serde_json::Value::Object(map)]
            }
        }
        _ => return Err("JSON bir dizi veya nesne olmalı.".into()),
    };

    let mut out = Vec::new();
    for (idx, item) in arr.into_iter().enumerate() {
        let Some(obj) = item.as_object() else { continue };
        let get_str = |keys: &[&str]| -> String {
            for k in keys {
                if let Some(s) = obj.get(*k).and_then(|v| v.as_str()) {
                    let t = s.trim();
                    if !t.is_empty() {
                        return t.to_string();
                    }
                }
            }
            String::new()
        };

        let cat = {
            let c = get_str(&["cat", "kategori", "category"]);
            if c.is_empty() { "Genel".into() } else { c }
        };
        let cefr = infer_cefr(&cat, &get_str(&["cefr", "seviye", "level"]));
        let rating = obj
            .get("rating")
            .and_then(|v| v.as_i64())
            .map(|r| r as i32)
            .unwrap_or_else(|| cefr_rating(&cefr));
        let ex = get_str(&["ex", "ornek", "hint", "example"]);
        let sub = get_str(&["sub", "alt", "subtitle"]);

        // MCQ algılama
        if let Some(opts_val) = obj.get("options").or_else(|| obj.get("siklar")).and_then(|v| v.as_array()) {
            let question = get_str(&["question", "soru", "q"]);
            let options: Vec<String> = opts_val
                .iter()
                .filter_map(|v| v.as_str().map(|s| s.trim().to_string()))
                .filter(|s| !s.is_empty())
                .collect();
            if !question.is_empty() && options.len() >= 2 {
                let ans_idx = obj
                    .get("answerIdx")
                    .or_else(|| obj.get("dogruIndex"))
                    .or_else(|| obj.get("answer"))
                    .and_then(|v| v.as_u64())
                    .unwrap_or(0) as usize;
                let id = format!(
                    "mcq_{}_{}",
                    if is_user { "u" } else { "b" },
                    question.to_lowercase().replace(' ', "_")
                );
                out.push(QuestionItem {
                    id,
                    kind: "mcq".into(),
                    en: String::new(),
                    tr: String::new(),
                    sub,
                    cat,
                    cefr,
                    rating,
                    ex,
                    question,
                    options,
                    answer_idx: ans_idx.min(3),
                    is_user,
                });
                continue;
            }
        }

        // Kelime çifti (EN ↔ TR)
        let en = get_str(&["en", "word", "ingilizce"]);
        let tr = get_str(&["tr", "meaning", "turkce"]);
        if !en.is_empty() && !tr.is_empty() {
            let id = format!(
                "pair_{}_{}_{}",
                if is_user { "u" } else { "b" },
                idx,
                en.to_lowercase().replace(' ', "_")
            );
            out.push(QuestionItem {
                id,
                kind: "pair".into(),
                en,
                tr,
                sub,
                cat,
                cefr,
                rating,
                ex,
                question: String::new(),
                options: Vec::new(),
                answer_idx: 0,
                is_user,
            });
        }
    }

    if out.is_empty() {
        Err("Geçerli soru bulunamadı.".into())
    } else {
        Ok(out)
    }
}

pub fn export_json_to_file(items: &[QuestionItem], filename: &str) -> Result<PathBuf, String> {
    let arr: Vec<serde_json::Value> = items
        .iter()
        .map(|it| {
            if it.kind == "mcq" {
                serde_json::json!({
                    "kind": "mcq",
                    "question": it.question,
                    "options": it.options,
                    "answerIdx": it.answer_idx,
                    "cat": it.cat,
                    "seviye": it.cefr,
                    "ornek": it.ex
                })
            } else {
                serde_json::json!({
                    "en": it.en,
                    "tr": it.tr,
                    "sub": it.sub,
                    "cat": it.cat,
                    "seviye": it.cefr,
                    "ornek": it.ex
                })
            }
        })
        .collect();
    let path = PathBuf::from(filename);
    let text = serde_json::to_string_pretty(&arr).map_err(|e| e.to_string())?;
    fs::write(&path, text).map_err(|e| e.to_string())?;
    Ok(path)
}
