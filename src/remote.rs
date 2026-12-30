use crate::sys;
use crate::update::b64_decode;
use crate::web::Shared;
use serde_json::{json, Value};
use std::sync::{Arc, Mutex};

const API: &str = "https://api.kiss.red/v1/studio/";
const MAX_IMAGE: usize = 1_048_576;

pub fn is_remote(path: &str) -> bool {
    path.starts_with("/api/card/") || path.starts_with("/api/pair/")
}

fn fail(code: u16, msg: &str) -> (u16, String) {
    (code, json!({"message": msg}).to_string())
}

fn reply(r: Option<(u16, String)>) -> (u16, String) {
    match r {
        Some((code, body)) if serde_json::from_str::<Value>(&body).is_ok() => (code, body),
        Some((code, _)) => fail(code, "kiss.red answered something unexpected"),
        None => fail(503, "Could not reach kiss.red. Check your internet and try again."),
    }
}

pub fn kind_of(bytes: &[u8]) -> Option<(&'static str, &'static str)> {
    if bytes.starts_with(&[0x89, b'P', b'N', b'G']) {
        Some(("png", "image/png"))
    } else if bytes.starts_with(&[0xff, 0xd8, 0xff]) {
        Some(("jpg", "image/jpeg"))
    } else if bytes.len() > 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        Some(("webp", "image/webp"))
    } else {
        None
    }
}

fn card_index(v: &Value) -> Option<u64> {
    let n = v.get("card").and_then(Value::as_u64).unwrap_or(0);
    (n < 5).then_some(n)
}

pub fn call(shared: &Arc<Mutex<Shared>>, path: &str, body: &str) -> (u16, String) {
    let token = shared.lock().unwrap().cfg.get("token").and_then(Value::as_str).unwrap_or("").to_string();
    if token.len() != 64 {
        return fail(401, "Connect your kiss.red account first.");
    }
    if body.len() > 1_600_000 {
        return fail(413, "That is too big.");
    }
    let v: Value = serde_json::from_str(body).unwrap_or(Value::Null);
    let changed = |r: (u16, String)| {
        if r.0 < 300 {
            shared.lock().unwrap().dirty = true;
        }
        r
    };
    match path {
        "/api/card/get" => reply(sys::http_call("GET", &format!("{API}presence-card"), &token, None, 20)),
        "/api/card/save" => {
            if body.len() > 8192 {
                return fail(413, "That is too long.");
            }
            changed(reply(sys::http_call("PUT", &format!("{API}presence-card"), &token, Some(body), 20)))
        }
        "/api/card/slot-delete" => match v.get("slot").and_then(Value::as_u64).filter(|n| (1..5).contains(n)) {
            Some(n) => changed(reply(sys::http_call("DELETE", &format!("{API}presence-card/slot/{n}"), &token, None, 20))),
            None => fail(400, "Unknown card."),
        },
        "/api/card/image-delete" => {
            let which = v.get("slot").and_then(Value::as_str).filter(|s| *s == "large" || *s == "small");
            match (which, card_index(&v)) {
                (Some(w), Some(c)) => changed(reply(sys::http_call("DELETE", &format!("{API}presence-card/image/{w}?card={c}"), &token, None, 20))),
                _ => fail(400, "Unknown image."),
            }
        }
        "/api/card/image" => {
            let which = v.get("slot").and_then(Value::as_str).filter(|s| *s == "large" || *s == "small");
            let (Some(w), Some(c)) = (which, card_index(&v)) else { return fail(400, "Unknown image.") };
            let Some(bytes) = v.get("data").and_then(Value::as_str).and_then(b64_decode) else { return fail(400, "Could not read that file.") };
            if bytes.is_empty() || bytes.len() > MAX_IMAGE {
                return fail(413, "The image must be 1 MB or less.");
            }
            let Some((ext, mime)) = kind_of(&bytes) else { return fail(400, "Use a PNG, JPG or WebP image.") };
            let file = std::env::temp_dir().join(format!("kiss-red-upload-{}.{ext}", std::process::id()));
            if std::fs::write(&file, &bytes).is_err() {
                return fail(500, "Could not prepare the image.");
            }
            let card = c.to_string();
            let r = sys::http_upload(&format!("{API}presence-card/image"), &token, &[("slot", w), ("card", card.as_str())], &file, mime);
            let _ = std::fs::remove_file(&file);
            changed(reply(r))
        }
        "/api/pair/get" => reply(sys::http_call("GET", &format!("{API}presence-pair"), &token, None, 20)),
        "/api/pair/request" => {
            let h = v.get("handle").and_then(Value::as_str).unwrap_or("");
            changed(reply(sys::http_call("POST", &format!("{API}presence-pair"), &token, Some(&json!({"handle": h}).to_string()), 20)))
        }
        "/api/pair/accept" => changed(reply(sys::http_call("POST", &format!("{API}presence-pair/accept"), &token, Some("{}"), 20))),
        "/api/pair/end" => changed(reply(sys::http_call("POST", &format!("{API}presence-pair/end"), &token, Some("{}"), 20))),
        _ => fail(404, "Unknown."),
    }
}
