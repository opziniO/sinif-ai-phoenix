use crate::models::{FirebaseAuthState, FirebaseConfig, LeaderboardEntry, Profile};
use serde_json::{json, Value};
use std::time::Duration;

#[derive(Debug)]
pub enum NetEvent {
    LeaderboardLoaded {
        entries: Vec<LeaderboardEntry>,
        status: String,
    },
    ScorePushed {
        ok: bool,
        auth: Option<FirebaseAuthState>,
        message: String,
    },
    UpdateChecked {
        message: String,
    },
}

fn ensure_auth(cfg: &FirebaseConfig, existing: Option<FirebaseAuthState>) -> Result<FirebaseAuthState, String> {
    if let Some(a) = existing {
        if !a.id_token.is_empty() && !a.uid.is_empty() {
            return Ok(a);
        }
    }
    let url = format!(
        "https://identitytoolkit.googleapis.com/v1/accounts:signUp?key={}",
        cfg.api_key.trim()
    );
    let resp = ureq::post(&url)
        .timeout(Duration::from_secs(5))
        .send_json(json!({ "returnSecureToken": true }))
        .map_err(|e| format!("Kimlik doğrulama hatası: {e}"))?;
    let val: Value = resp.into_json().map_err(|e| e.to_string())?;
    let uid = val["localId"].as_str().unwrap_or("").to_string();
    let id_token = val["idToken"].as_str().unwrap_or("").to_string();
    let refresh_token = val["refreshToken"].as_str().unwrap_or("").to_string();
    if uid.is_empty() || id_token.is_empty() {
        return Err("Boş auth yanıtı.".into());
    }
    Ok(FirebaseAuthState { uid, id_token, refresh_token })
}

pub fn push_score_blocking(
    cfg: &FirebaseConfig,
    existing_auth: Option<FirebaseAuthState>,
    profile: &Profile,
    active_badge: &str,
) -> NetEvent {
    if cfg.api_key.trim().is_empty() || cfg.project_id.trim().is_empty() {
        return NetEvent::ScorePushed {
            ok: false,
            auth: None,
            message: "FIREBASE_API_KEY tanımlı değil (çevrimdışı mod).".into(),
        };
    }

    let auth = match ensure_auth(cfg, existing_auth) {
        Ok(a) => a,
        Err(e) => {
            return NetEvent::ScorePushed { ok: false, auth: None, message: e };
        }
    };

    let url = format!(
        "https://firestore.googleapis.com/v1/projects/{}/databases/(default)/documents/{}/{}?key={}",
        cfg.project_id.trim(),
        cfg.collection.trim(),
        auth.uid,
        cfg.api_key.trim()
    );

    let name = if profile.name.trim().is_empty() {
        "ÖĞRENCİ"
    } else {
        profile.name.trim()
    };

    let body = json!({
        "fields": {
            "name": { "stringValue": name },
            "elo": { "integerValue": profile.elo.max(100).to_string() },
            "badge": { "stringValue": active_badge },
            "birthYear": { "stringValue": profile.birth.trim() },
            "correct": { "integerValue": profile.correct.to_string() },
            "wrong": { "integerValue": profile.wrong.to_string() }
        }
    });

    match ureq::request("PATCH", &url)
        .timeout(Duration::from_secs(5))
        .set("Authorization", &format!("Bearer {}", auth.id_token))
        .send_json(body)
    {
        Ok(_) => NetEvent::ScorePushed {
            ok: true,
            auth: Some(auth),
            message: "Skor buluta gönderildi.".into(),
        },
        Err(e) => NetEvent::ScorePushed {
            ok: false,
            auth: Some(auth),
            message: format!("Gönderim başarısız: {e}"),
        },
    }
}

pub fn fetch_leaderboard_blocking(cfg: &FirebaseConfig) -> NetEvent {
    if cfg.api_key.trim().is_empty() || cfg.project_id.trim().is_empty() {
        return NetEvent::LeaderboardLoaded {
            entries: Vec::new(),
            status: "Çevrimdışı önizleme (FIREBASE_API_KEY yok)".into(),
        };
    }

    let url = format!(
        "https://firestore.googleapis.com/v1/projects/{}/databases/(default)/documents:runQuery?key={}",
        cfg.project_id.trim(),
        cfg.api_key.trim()
    );

    let query = json!({
        "structuredQuery": {
            "from": [{ "collectionId": cfg.collection.trim() }],
            "orderBy": [{ "field": { "fieldPath": "elo" }, "direction": "DESCENDING" }],
            "limit": 50
        }
    });

    let resp = match ureq::post(&url).timeout(Duration::from_secs(5)).send_json(query) {
        Ok(r) => r,
        Err(e) => {
            return NetEvent::LeaderboardLoaded {
                entries: Vec::new(),
                status: format!("Bağlantı hatası: {e}"),
            };
        }
    };

    let arr: Vec<Value> = match resp.into_json() {
        Ok(v) => v,
        Err(e) => {
            return NetEvent::LeaderboardLoaded {
                entries: Vec::new(),
                status: format!("JSON okunamadı: {e}"),
            };
        }
    };

    let mut entries = Vec::new();
    for row in arr {
        let Some(doc) = row.get("document") else { continue };
        let Some(fields) = doc.get("fields") else { continue };
        let doc_name = doc["name"].as_str().unwrap_or("");
        let uid = doc_name.rsplit('/').next().unwrap_or("").to_string();
        let name = fields["name"]["stringValue"].as_str().unwrap_or("OYUNCU").to_string();
        let badge = fields["badge"]["stringValue"].as_str().unwrap_or("y2026").to_string();
        let elo = fields["elo"]["integerValue"]
            .as_str()
            .and_then(|s| s.parse::<i32>().ok())
            .or_else(|| fields["elo"]["integerValue"].as_i64().map(|n| n as i32))
            .unwrap_or(1000);
        entries.push(LeaderboardEntry { uid, name, elo, badge });
    }

    entries.sort_by(|a, b| b.elo.cmp(&a.elo));
    NetEvent::LeaderboardLoaded {
        entries,
        status: "Canlı Firestore sıralaması".into(),
    }
}

pub fn check_update_blocking(version_url: &str, current_version: &str) -> NetEvent {
    if version_url.trim().is_empty() {
        return NetEvent::UpdateChecked {
            message: format!("Güncel sürüm: {current_version} (SINIF_AI_VERSION_URL ayarlı değil)"),
        };
    }
    match ureq::get(version_url.trim()).timeout(Duration::from_secs(5)).call() {
        Ok(resp) => match resp.into_json::<Value>() {
            Ok(v) => {
                let remote = v["version"]
                    .as_str()
                    .or_else(|| v["versionName"].as_str())
                    .unwrap_or("?");
                if remote != current_version {
                    NetEvent::UpdateChecked {
                        message: format!("Yeni sürüm mevcut: {remote} (mevcut: {current_version})"),
                    }
                } else {
                    NetEvent::UpdateChecked {
                        message: format!("Uygulama güncel ({current_version})."),
                    }
                }
            }
            Err(e) => NetEvent::UpdateChecked { message: format!("Sürüm JSON hatası: {e}") },
        },
        Err(e) => NetEvent::UpdateChecked { message: format!("Kontrol edilemedi: {e}") },
    }
}
