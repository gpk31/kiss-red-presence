use crate::sys;
use crate::web::Shared;
use ed25519_dalek::{Signature, VerifyingKey};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

pub const PUBLIC_KEY_HEX: &str = "38526be6a89b00a8ba74a567e029a2e38c7ee88dfa21a188acd0f3c2f2fd9f0b";
const MANIFEST_URL: &str = "https://kiss.red/get/presence/latest.json";
const MAX_SIZE: u64 = 6 * 1024 * 1024;
const EVERY: Duration = Duration::from_secs(6 * 3600);

#[derive(Debug, PartialEq)]
pub struct Release {
    pub version: String,
    pub sha256: String,
    pub size: u64,
}

pub fn parse_version(s: &str) -> Option<(u32, u32, u32)> {
    let mut it = s.trim().split('.');
    let a = it.next()?.parse().ok()?;
    let b = it.next()?.parse().ok()?;
    let c = it.next()?.parse().ok()?;
    if it.next().is_some() {
        return None;
    }
    Some((a, b, c))
}

pub fn is_newer(remote: &str, local: &str) -> bool {
    match (parse_version(remote), parse_version(local)) {
        (Some(r), Some(l)) => r > l,
        _ => false,
    }
}

fn hex_decode(s: &str) -> Option<Vec<u8>> {
    if s.len() % 2 != 0 {
        return None;
    }
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(s.get(i..i + 2)?, 16).ok()).collect()
}

fn b64_decode(s: &str) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let mut acc = 0u32;
    let mut bits = 0;
    for c in s.trim_end_matches('=').bytes() {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        } as u32;
        acc = (acc << 6) | v;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
            acc &= (1 << bits) - 1;
        }
    }
    Some(out)
}

pub fn verify_manifest(key_hex: &str, text: &str, platform: &str) -> Option<Release> {
    let outer: Value = serde_json::from_str(text).ok()?;
    let m = outer.get("m")?.as_str()?;
    let sig = b64_decode(outer.get("s")?.as_str()?)?;
    let key: [u8; 32] = hex_decode(key_hex)?.try_into().ok()?;
    let key = VerifyingKey::from_bytes(&key).ok()?;
    let sig = Signature::from_slice(&sig).ok()?;
    key.verify_strict(m.as_bytes(), &sig).ok()?;
    let inner: Value = serde_json::from_str(m).ok()?;
    let version = inner.get("version")?.as_str()?.to_string();
    parse_version(&version)?;
    let f = inner.get("files")?.get(platform)?;
    let sha256 = f.get("sha256")?.as_str()?.to_ascii_lowercase();
    let size = f.get("size")?.as_u64()?;
    if sha256.len() != 64 || hex_decode(&sha256).is_none() || size == 0 || size > MAX_SIZE {
        return None;
    }
    Some(Release { version, sha256, size })
}

pub fn file_sha256(path: &Path) -> Option<String> {
    let bytes = std::fs::read(path).ok()?;
    Some(Sha256::digest(&bytes).iter().map(|b| format!("{b:02x}")).collect())
}

pub fn platform() -> &'static str {
    if cfg!(windows) {
        "windows"
    } else if cfg!(target_os = "macos") {
        "mac"
    } else {
        "linux"
    }
}

pub fn cleanup() {
    if let Ok(exe) = std::env::current_exe() {
        let _ = std::fs::remove_file(exe.with_extension("old"));
        let _ = std::fs::remove_file(exe.with_extension("new"));
    }
}

fn set(shared: &Arc<Mutex<Shared>>, text: &str) {
    shared.lock().unwrap().update = text.to_string();
}

fn enabled(shared: &Arc<Mutex<Shared>>) -> bool {
    shared.lock().unwrap().cfg.get("autoUpdate").and_then(Value::as_bool).unwrap_or(true)
}

#[cfg(windows)]
fn install(shared: &Arc<Mutex<Shared>>, rel: &Release) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|_| "no path".to_string())?;
    let new = exe.with_extension("new");
    let old = exe.with_extension("old");
    let _ = std::fs::remove_file(&new);
    let url = format!("https://kiss.red/get/presence/{}", platform());
    if !sys::http_download(&url, &new, MAX_SIZE) {
        let _ = std::fs::remove_file(&new);
        return Err("download".into());
    }
    let ok = std::fs::metadata(&new).map(|m| m.len() == rel.size).unwrap_or(false) && file_sha256(&new).as_deref() == Some(rel.sha256.as_str());
    if !ok {
        let _ = std::fs::remove_file(&new);
        return Err("checksum".into());
    }
    if !sys::reports_version(&new, &rel.version) {
        let _ = std::fs::remove_file(&new);
        return Err("self-test".into());
    }
    set(shared, &format!("Updating to {}...", rel.version));
    let _ = std::fs::remove_file(&old);
    std::fs::rename(&exe, &old).map_err(|_| "rename".to_string())?;
    if std::fs::rename(&new, &exe).is_err() {
        let _ = std::fs::rename(&old, &exe);
        return Err("replace".into());
    }
    if !sys::spawn_updated(&exe) {
        let _ = std::fs::remove_file(&exe);
        let _ = std::fs::rename(&old, &exe);
        return Err("start".into());
    }
    shared.lock().unwrap().quit = true;
    Ok(())
}

#[cfg(not(windows))]
fn install(_shared: &Arc<Mutex<Shared>>, _rel: &Release) -> Result<(), String> {
    Err("manual".into())
}

pub fn check_once(shared: &Arc<Mutex<Shared>>) {
    if sys::is_packaged() || !enabled(shared) {
        set(shared, "");
        return;
    }
    let Some((200, body)) = sys::http_get(MANIFEST_URL, 15) else { return };
    let Some(rel) = verify_manifest(PUBLIC_KEY_HEX, &body, platform()) else {
        sys::log("update: manifest rejected");
        return;
    };
    if !is_newer(&rel.version, env!("CARGO_PKG_VERSION")) {
        set(shared, "");
        return;
    }
    sys::log(&format!("update: {} available", rel.version));
    match install(shared, &rel) {
        Ok(()) => sys::log("update: installed"),
        Err(e) => {
            sys::log(&format!("update: {e}"));
            set(shared, &format!("Version {} is available. Download it from kiss.red/studio.", rel.version));
        }
    }
}

pub fn start(shared: Arc<Mutex<Shared>>) {
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(25));
        loop {
            check_once(&shared);
            std::thread::sleep(EVERY);
        }
    });
}
