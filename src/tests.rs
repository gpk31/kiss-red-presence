use crate::ipc::*;
use crate::logic::*;
use crate::web::{self, Shared};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::sync::{Arc, Mutex};

fn hdr(pairs: &[(&str, &str)]) -> HashMap<String, String> {
    pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
}

#[test]
fn frames_round_trip_and_split() {
    let a = encode_frame(OP_FRAME, &json!({"cmd": "SET_ACTIVITY", "x": "é"}));
    let mut buf = a[..5].to_vec();
    assert_eq!(take_frame(&mut buf), Ok(None));
    buf.extend_from_slice(&a[5..]);
    buf.extend_from_slice(&encode_frame(OP_PING, &json!({"n": 1})));
    assert_eq!(take_frame(&mut buf), Ok(Some((OP_FRAME, json!({"cmd": "SET_ACTIVITY", "x": "é"})))));
    assert_eq!(take_frame(&mut buf), Ok(Some((OP_PING, json!({"n": 1})))));
    assert_eq!(take_frame(&mut buf), Ok(None));
}

#[test]
fn oversized_frame_is_refused() {
    let mut buf = vec![1, 0, 0, 0, 0, 0, 0, 0x40];
    assert_eq!(take_frame(&mut buf), Err(()));
}

#[test]
fn media_lines() {
    let t = parse_media_line(r#"{"app":"Spotify.exe","title":" sweet ","artist":"kitty","album":"","status":4,"pos":12.5,"dur":200}"#).unwrap();
    assert_eq!((t.playing, t.title.as_str(), t.artist.as_str(), t.pos, t.dur), (true, "sweet", "kitty", 12.5, 200.0));
    assert!(!parse_media_line(r#"{"title":"x","status":5}"#).unwrap().playing);
    assert_eq!(parse_media_line("{}"), Some(Track::default()));
    assert_eq!(parse_media_line(r#"{"error":"boom"}"#), None);
    assert_eq!(parse_media_line("nope"), None);
}

#[test]
fn music_activity_is_a_listening_card() {
    let t = Track { playing: true, app: "a".into(), title: "sweet".into(), artist: "kitty".into(), album: "Album".into(), pos: 31.0, dur: 120.0 };
    let a = build_music_activity(&t, Some("https://is1-ssl.mzstatic.com/x/512x512bb.jpg"), false, 1_800_000_000_000, "");
    assert_eq!(a["type"], 2);
    assert_eq!(a["details"], "sweet");
    assert_eq!(a["state"], "kitty");
    assert_eq!(a["timestamps"]["start"], 1_800_000_000_000i64 - 31_000);
    assert!(a["timestamps"].get("end").is_none());
    assert_eq!(a["assets"]["large_text"], "Album");
    let b = build_music_activity(&Track { title: "a".into(), dur: 100.0, ..Default::default() }, None, true, 1_000_000, "anna");
    assert_eq!(b["timestamps"]["end"], 1_100_000);
    assert!(b["details"].as_str().unwrap().chars().count() >= 2);
    assert!(b.get("assets").is_none());
}

#[test]
fn cover_must_match_and_come_from_apple() {
    let r = json!([
        {"trackName": "Other", "artistName": "kitty", "artworkUrl100": "https://is1-ssl.mzstatic.com/a/100x100bb.jpg"},
        {"trackName": "Sweet", "artistName": "Kitty", "artworkUrl100": "https://evil.example/a/100x100bb.jpg"},
        {"trackName": "Sweet (feat. X)", "artistName": "Kitty", "artworkUrl100": "https://is1-ssl.mzstatic.com/a/100x100bb.jpg"}
    ]);
    assert_eq!(pick_cover(&r, "sweet", "kitty"), Some("https://is1-ssl.mzstatic.com/a/512x512bb.jpg".to_string()));
    assert_eq!(pick_cover(&r, "nothing", "kitty"), None);
}

#[test]
fn card_becomes_an_activity_with_the_note() {
    let c = parse_card(&json!({"handle": "anna", "kind": "watching", "title": " kiss me ", "bio": "hello",
        "large_url": "https://media.kiss.red/u/7/pc_large-0123456789abcdef.png", "small_url": "https://evil.example/x.png"})).unwrap();
    assert_eq!(c.kind, 3);
    assert_eq!(c.small, "");
    let a = build_card_activity(&c, 1_800_000_000_000, false);
    assert_eq!(a["details"], "kiss me");
    assert_eq!(a["state"], "kiss.red/anna");
    assert_eq!(a["status_display_type"], 1);
    assert_eq!(a["assets"]["large_text"], "hello");
    assert!(a["assets"].get("small_image").is_none());
    assert_eq!(a["buttons"][0]["url"], "https://kiss.red/anna");
    assert_eq!(a["buttons"][0]["label"], "visit kiss.red/anna");
    assert_eq!(visit_label("averyveryverylongusername1234"), "visit my kiss.red");
    let n = build_card_activity(&c, 1_800_000_000_000, true);
    assert_eq!((n["name"].as_str(), n["details"].as_str(), n["state"].as_str(), n["status_display_type"].as_i64()), (Some("kiss.red/anna"), Some("kiss me"), Some("hello"), Some(0)));
    let l = parse_card(&json!({"handle": "anna", "kind": "listening", "title": "x1", "bio": "hello"})).unwrap();
    let la = build_card_activity(&l, 1, true);
    assert_eq!(la["state"], "hello");
    assert!(la["assets"].get("large_text").is_none());
    let longbio = "one two three four five six seven eight nine ten eleven twelve thirteen fourteen fifteen sixteen seventeen eighteen";
    let ln = parse_card(&json!({"handle": "anna", "kind": "listening", "title": "x1", "bio": longbio})).unwrap();
    let na = build_card_activity(&ln, 1, true);
    let (h, r) = (na["state"].as_str().unwrap(), na["assets"]["large_text"].as_str().unwrap());
    assert!(h.chars().count() <= 40 && !h.ends_with(' ') && format!("{h} {r}") == longbio, "{h}|{r}");
    let art = parse_card(&json!({"handle": "anna", "kind": "listening", "title": "x1", "bio": "ab\ncd\n\n ef"})).unwrap();
    assert_eq!(build_card_activity(&art, 1, true)["state"], "ab cd  ef");
    let wa = build_card_activity(&parse_card(&json!({"handle": "anna", "kind": "watching", "title": "x1", "bio": longbio})).unwrap(), 1, true);
    assert_eq!(wa["assets"]["large_text"], longbio);
}

#[test]
fn handles_and_ids() {
    assert!(is_handle("a_b.c-1") && !is_handle("A b") && !is_handle("a"));
    assert!(is_client_id("1587724861566877708") && !is_client_id("abc"));
    assert_eq!(clean_handle(" https://www.kiss.red/Anna/ "), "anna");
    assert_eq!(clean_handle("kiss.red/anna"), "anna");
    assert_eq!(clean_handle("anna"), "anna");
    assert_eq!(percent_encode("a b&é"), "a%20b%26%C3%A9");
    assert_eq!(clip("a\u{0}b", 5), "a b");
}

#[test]
fn dashboard_is_local_only_and_validates() {
    let dir = std::env::temp_dir().join(format!("krs-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::env::set_var("XDG_CONFIG_HOME", &dir);
    let shared = Arc::new(Mutex::new(Shared::default()));
    let (code, out) = web::handle(&shared, "/api/status", "");
    assert_eq!(code, 200);
    let st: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(st["configured"], false);
    assert!(web::page_html().contains("window.ipc.postMessage") && !web::page_html().contains("127.0.0.1"), "the page talks to the app, not to an address");

    assert_eq!(web::handle(&shared, "/api/config", &json!({"mode": "weird"}).to_string()).0, 400);
    assert_eq!(web::handle(&shared, "/api/nope", "").0, 404);
    let body = json!({"handle": "someone-else", "mode": "card", "cover": true, "startup": false}).to_string();
    let (code, out) = web::handle(&shared, "/api/config", &body);
    assert_eq!(code, 200, "{out}");
    let st: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(st["handle"], "", "the panel cannot set the username");
    assert_eq!(st["verified"], false);
    assert!(shared.lock().unwrap().dirty);
    shared.lock().unwrap().cfg.insert("handle".into(), json!("anna"));
    shared.lock().unwrap().cfg.insert("token".into(), json!("a".repeat(64)));
    let (_, out) = web::handle(&shared, "/api/status", "");
    let st: Value = serde_json::from_str(&out).unwrap();
    assert_eq!((st["verified"].as_bool(), st["configured"].as_bool()), (Some(true), Some(true)));
    assert!(!shared.lock().unwrap().connect);
    web::handle(&shared, "/api/connect", "{}");
    assert!(shared.lock().unwrap().connect);
    web::handle(&shared, "/api/disconnect", "{}");
    assert!(shared.lock().unwrap().disconnect);

    assert!(!shared.lock().unwrap().quit);
    assert_eq!(web::handle(&shared, "/api/quit", "{}").0, 200);
    assert!(shared.lock().unwrap().quit);
}

#[test]
#[cfg(unix)]
fn ipc_handshake_and_set_activity_against_a_fake_discord() {
    use std::os::unix::net::UnixListener;
    let dir = std::env::temp_dir().join(format!("krs-ipc-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::env::set_var("XDG_RUNTIME_DIR", &dir);
    let listener = UnixListener::bind(dir.join("discord-ipc-0")).unwrap();
    let seen: Arc<Mutex<Vec<(u32, Value)>>> = Arc::new(Mutex::new(Vec::new()));
    let seen2 = seen.clone();
    std::thread::spawn(move || {
        let (mut s, _) = listener.accept().unwrap();
        let mut buf = Vec::new();
        let mut tmp = [0u8; 1024];
        loop {
            let n = match s.read(&mut tmp) { Ok(0) | Err(_) => return, Ok(n) => n };
            buf.extend_from_slice(&tmp[..n]);
            while let Ok(Some((op, v))) = take_frame(&mut buf) {
                if op == OP_HANDSHAKE {
                    s.write_all(&encode_frame(OP_FRAME, &json!({"cmd": "DISPATCH", "evt": "READY", "data": {}}))).unwrap();
                    s.write_all(&encode_frame(OP_PING, &json!({"n": 7}))).unwrap();
                }
                seen2.lock().unwrap().push((op, v));
            }
        }
    });
    let mut d = Discord::new("123456789012345678");
    assert!(d.connect());
    assert!(d.set_activity(Some(&json!({"type": 2, "details": "sweet"}))));
    for _ in 0..40 {
        if seen.lock().unwrap().len() >= 3 { break; }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    let s = seen.lock().unwrap();
    assert_eq!(s[0], (OP_HANDSHAKE, json!({"v": 1, "client_id": "123456789012345678"})));
    assert!(s.iter().any(|(op, v)| *op == OP_PONG && v["n"] == 7), "ping is answered");
    let act = s.iter().find(|(op, v)| *op == OP_FRAME && v["cmd"] == "SET_ACTIVITY").unwrap();
    assert_eq!(act.1["args"]["activity"]["details"], "sweet");
}

#[test]
fn mac_and_linux_player_lines() {
    let t = parse_tab_line("Spotify\tSong\tArtist\tAlbum\t12,5\t200", true, 1.0).unwrap();
    assert!(t.playing && t.title == "Song" && t.app == "Spotify" && (t.pos - 12.5).abs() < 1e-9 && t.dur == 200.0);
    assert_eq!(parse_tab_line("", true, 1.0).unwrap().title, "");
    let l = parse_tab_line("Paused\tvlc\tT\tA\tB\t5000000\t180000000", false, 1_000_000.0).unwrap();
    assert!(!l.playing && l.pos == 5.0 && l.dur == 180.0);
}

#[test]
fn app_link_and_auto_lookup_helpers() {
    assert_eq!(parse_link("kiss-red://connect?user=Anna"), Some("anna".to_string()));
    assert_eq!(parse_link("kiss-red://connect?user=../x"), None);
    assert_eq!(parse_link("https://kiss.red/anna"), None);
}

#[test]
fn update_manifest_signature_and_versions() {
    use ed25519_dalek::{Signer, SigningKey};
    let sk = SigningKey::from_bytes(&[7u8; 32]);
    let key_hex: String = sk.verifying_key().to_bytes().iter().map(|b| format!("{b:02x}")).collect();
    let m = format!(r#"{{"version":"3.4.0","issued":1,"files":{{"windows":{{"sha256":"{}","size":800000}}}}}}"#, "ab".repeat(32));
    let sig = sk.sign(m.as_bytes()).to_bytes();
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut s = String::new();
    for c in sig.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        s.push(T[(n >> 18) as usize & 63] as char);
        s.push(T[(n >> 12) as usize & 63] as char);
        s.push(if c.len() > 1 { T[(n >> 6) as usize & 63] as char } else { '=' });
        s.push(if c.len() > 2 { T[n as usize & 63] as char } else { '=' });
    }
    let text = serde_json::json!({"m": m, "s": s}).to_string();
    let rel = crate::update::verify_manifest(&key_hex, &text, "windows").unwrap();
    assert_eq!(rel.version, "3.4.0");
    assert_eq!(rel.size, 800000);
    assert!(crate::update::verify_manifest(&key_hex, &text, "mac").is_none());
    let tampered = text.replace("3.4.0", "3.9.0");
    assert!(crate::update::verify_manifest(&key_hex, &tampered, "windows").is_none());
    let other: String = SigningKey::from_bytes(&[8u8; 32]).verifying_key().to_bytes().iter().map(|b| format!("{b:02x}")).collect();
    assert!(crate::update::verify_manifest(&other, &text, "windows").is_none());
    assert!(crate::update::is_newer("3.10.0", "3.9.9"));
    assert!(!crate::update::is_newer("3.3.0", "3.3.0"));
    assert!(!crate::update::is_newer("3.2.9", "3.3.0"));
    assert!(!crate::update::is_newer("x", "3.3.0"));
}

#[test]
fn several_cards_and_second_button() {
    let v = serde_json::json!({
        "handle": "anna", "title": "main card", "bio": "x", "kind": "listening",
        "cards": [
            {"slot": 1, "name": "night", "title": "night owl", "bio": "sleepy", "kind": "playing", "btn_label": "my spotify", "btn_url": "https://open.spotify.com/user/x"},
            {"slot": 0, "name": "", "title": "main card", "bio": "x"},
            {"slot": 2, "title": "bad button", "btn_label": "go", "btn_url": "http://plain.example.com"},
            {"slot": 3, "title": "x"}
        ]
    });
    let list = crate::logic::parse_cards(&v);
    assert_eq!(list.iter().map(|c| c.slot).collect::<Vec<_>>(), vec![0, 1, 2]);
    assert_eq!(list[1].name, "night");
    let a = crate::logic::build_card_activity(&list[1], 1, true);
    assert_eq!(a["buttons"].as_array().unwrap().len(), 2);
    assert_eq!(a["buttons"][1]["label"], "my spotify");
    let b = crate::logic::build_card_activity(&list[2], 1, true);
    assert_eq!(b["buttons"].as_array().unwrap().len(), 1, "a plain http link is dropped");
    let old = serde_json::json!({"handle": "anna", "title": "just one", "bio": ""});
    assert_eq!(crate::logic::parse_cards(&old).len(), 1);
}

#[test]
fn schedule_windows() {
    assert_eq!(crate::logic::parse_sched("22:00-06:00"), Some((1320, 360)));
    assert_eq!(crate::logic::parse_sched("25:00-06:00"), None);
    assert_eq!(crate::logic::parse_sched("08:00-08:00"), None);
    assert_eq!(crate::logic::parse_sched(""), None);
    assert!(crate::logic::in_sched((1320, 360), 1400));
    assert!(crate::logic::in_sched((1320, 360), 120));
    assert!(!crate::logic::in_sched((1320, 360), 720));
    assert!(crate::logic::in_sched((480, 1020), 480));
    assert!(!crate::logic::in_sched((480, 1020), 1020));
}

#[test]
fn song_card_carries_the_name_and_button(){
    let t = Track { title: "song".into(), artist: "x".into(), ..Default::default() };
    let a = build_music_activity(&t, None, false, 1_000_000, "anna");
    assert_eq!(a["name"], "kiss.red/anna");
    assert_eq!(a["buttons"][0]["url"], "https://kiss.red/anna");
    assert!(build_music_activity(&t, None, false, 1_000_000, "")["name"].is_null());
}

#[test]
fn extras_and_partner() {
    use crate::logic::{extras_line, parse_date};
    let d = parse_date("2026-01-01").unwrap();
    assert_eq!(parse_date("2026-02-30").map(|_| ()), Some(()));
    assert_eq!(parse_date("1999-01-01"), None);
    assert_eq!(parse_date("nope"), None);
    assert_eq!(parse_date("2026-01-02").unwrap() - d, 1);
    assert_eq!(extras_line(Some(1204), Some(d), "together", d + 214), "214 days together \u{b7} 1,204 views");
    assert_eq!(extras_line(Some(1), Some(d), "", d + 1), "1 day together \u{b7} 1 view");
    assert_eq!(extras_line(None, Some(d), "x", d - 1), "");
    assert_eq!(extras_line(Some(0), None, "", 0), "0 views");
    let v = json!({"handle": "anna", "title": "hello", "bio": "a b c", "views": 12, "partner": {"handle": "bob"}});
    let list = crate::logic::parse_cards(&v);
    assert_eq!(list[0].extra, "12 views");
    assert_eq!(list[0].partner, "bob");
    let a = build_card_activity(&list[0], 1, true);
    assert_eq!(a["state"], "12 views");
    assert_eq!(a["assets"]["large_text"], "a b c");
    assert_eq!(a["buttons"][1]["url"], "https://kiss.red/bob");
    let b = build_card_activity(&list[0], 1, false);
    assert_eq!(b["assets"]["large_text"], "12 views \u{b7} a b c");
    let bad = crate::logic::parse_cards(&json!({"handle": "anna", "title": "hello", "partner": {"handle": "x y"}}));
    assert_eq!(bad[0].partner, "");
    assert_eq!(build_card_activity(&bad[0], 1, true)["buttons"].as_array().unwrap().len(), 1);
}

#[test]
fn app_editing_routes_and_image_sniffing() {
    use crate::remote::{is_remote, kind_of};
    assert!(is_remote("/api/card/save") && is_remote("/api/pair/get") && !is_remote("/api/config") && !is_remote("/api/status"));
    assert_eq!(kind_of(&[0x89, b'P', b'N', b'G', 1, 2]).map(|k| k.0), Some("png"));
    assert_eq!(kind_of(&[0xff, 0xd8, 0xff, 0xe0]).map(|k| k.1), Some("image/jpeg"));
    assert_eq!(kind_of(b"RIFF\0\0\0\0WEBPVP8 ").map(|k| k.0), Some("webp"));
    assert!(kind_of(b"GIF89a....").is_none());
    assert!(kind_of(b"<svg></svg>").is_none());
}

#[test]
fn app_editing_needs_a_connection() {
    use std::sync::{Arc, Mutex};
    let sh = Arc::new(Mutex::new(crate::web::Shared::default()));
    let (code, body) = crate::remote::call(&sh, "/api/card/get", "{}");
    assert_eq!(code, 401);
    assert!(body.contains("Connect"));
    sh.lock().unwrap().cfg.insert("token".into(), serde_json::json!("a".repeat(64)));
    assert_eq!(crate::remote::call(&sh, "/api/card/slot-delete", "{\"slot\":0}").0, 400);
    assert_eq!(crate::remote::call(&sh, "/api/card/image", "{\"slot\":\"large\",\"card\":9,\"data\":\"AAAA\"}").0, 400);
    assert_eq!(crate::remote::call(&sh, "/api/card/image", "{\"slot\":\"large\",\"card\":0,\"data\":\"AAAA\"}").0, 400);
}
