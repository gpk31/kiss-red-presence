#![cfg_attr(windows, windows_subsystem = "windows")]
#![allow(unused_imports, dead_code)]
mod app;
mod ipc;
mod logic;
mod single;
mod sys;
mod remote;
mod update;
mod web;

use logic::*;
use serde_json::{json, Value};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};
use std::thread::sleep;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use web::Shared;

const POLL: Duration = Duration::from_secs(2);
const MIN_GAP: Duration = Duration::from_secs(5);
const DRIFT_MS: i64 = 4000;
const CARD_POLL: Duration = Duration::from_secs(60);

fn now_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

struct Desired {
    key: String,
    start: i64,
    label: String,
    activity: Value,
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "--version") {
        println!("kiss-red-presence {}", env!("CARGO_PKG_VERSION"));
        return;
    }
    if args.iter().any(|a| a == "--update-now") {
        let shared = Arc::new(Mutex::new(Shared::default()));
        update::check_once(&shared);
        println!("{}", shared.lock().unwrap().update);
        return;
    }
    if args.iter().any(|a| a == "--startup-off") {
        sys::set_autostart(false);
        return;
    }
    let selftest = args.iter().any(|a| a == "--selftest-panel");
    let background = args.iter().any(|a| a == "--background") || sys::started_by_windows();

    if selftest {
        let shared = Arc::new(Mutex::new(Shared::default()));
        {
            let mut s = shared.lock().unwrap();
            s.cfg.insert("handle".into(), json!("kiss"));
            s.cfg.insert("mode".into(), json!("card"));
            s.discord = true;
            s.card = "ok".into();
            s.showing = "your card (kitty)".into();
            s.card_info = json!({"title": "kitty", "bio": "sweet little vampire", "large": "", "small": "", "kind": 2});
        }
        let app = app::new_loop();
        app::run(app, shared, true, true);
    }
    if let Some(h) = args.iter().find_map(|a| parse_link(a)) {
        sys::save_pending(&h);
    }
    sys::retire_old_copy();
    let after_update = args.iter().any(|a| a == "--after-update");
    let mut tries = 0;
    let instance = loop {
        match single::acquire() {
            single::Role::First(i) => break i,
            single::Role::Second => {
                tries += 1;
                if !after_update || tries > 40 {
                    return;
                }
                sleep(Duration::from_millis(300));
            }
        }
    };
    update::cleanup();
    sys::log("start");
    sys::register_protocol();

    let mut cfg = sys::load_config();
    let shared = Arc::new(Mutex::new(Shared { cfg, ..Default::default() }));
    let configured = {
        if sys::take_pending().is_some() {
            shared.lock().unwrap().connect = true;
        }
        let s = shared.lock().unwrap();
        let mode = s.cfg.get("mode").and_then(Value::as_str).unwrap_or("card");
        mode == "music" || is_handle(s.cfg.get("handle").and_then(Value::as_str).unwrap_or(""))
    };
    if shared.lock().unwrap().cfg.get("startup").and_then(Value::as_bool).unwrap_or(false) {
        sys::set_autostart(true);
    }
    let app = app::new_loop();
    let proxy = app.event_loop.create_proxy();
    instance.listen(move || {
        let _ = proxy.send_event(app::Ui::Open);
    });
    let worker = shared.clone();
    std::thread::spawn(move || run(worker));
    update::start(shared.clone());
    app::run(app, shared, !background || !configured, false)
}

pub fn apply_pending(shared: &Arc<Mutex<Shared>>) {
    if sys::take_pending().is_some() {
        shared.lock().unwrap().connect = true;
    }
}

static LINKING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn start_link(shared: &Arc<Mutex<Shared>>) {
    if LINKING.swap(true, std::sync::atomic::Ordering::SeqCst) {
        return;
    }
    let shared = shared.clone();
    std::thread::spawn(move || {
        link_flow(&shared);
        LINKING.store(false, std::sync::atomic::Ordering::SeqCst);
    });
}

fn set_link(shared: &Arc<Mutex<Shared>>, text: &str) {
    shared.lock().unwrap().link = text.to_string();
}

fn link_flow(shared: &Arc<Mutex<Shared>>) {
    let code = sys::http_post("https://api.kiss.red/v1/public/presence-link/start", None, "{}", 15)
        .filter(|(c, _)| *c == 200)
        .and_then(|(_, b)| serde_json::from_str::<Value>(&b).ok())
        .and_then(|v| v.get("code").and_then(Value::as_str).map(|s| s.to_string()))
        .filter(|c| c.len() == 20 && c.bytes().all(|b| b.is_ascii_hexdigit()));
    let Some(code) = code else {
        set_link(shared, "Could not reach kiss.red. Check your internet and press Connect again.");
        return;
    };
    sys::open_url(&format!("https://kiss.red/studio?link={code}"));
    {
        let mut s = shared.lock().unwrap();
        s.linkcode = code[..8].to_string();
        s.link = "Confirm on the kiss.red page that just opened. If that browser is not signed in, copy the link or type the code in kiss.red Studio, Discord tab, in any browser where you are signed in.".to_string();
    }
    let body = format!("{{\"code\":\"{code}\"}}");
    for _ in 0..200 {
        sleep(Duration::from_secs(3));
        let Some((status, text)) = sys::http_post("https://api.kiss.red/v1/public/presence-link/claim", None, &body, 15) else { continue };
        if status == 404 {
            shared.lock().unwrap().linkcode = String::new();
            set_link(shared, "That link expired. Press Connect to try again.");
            return;
        }
        if status != 200 {
            continue;
        }
        let Ok(v) = serde_json::from_str::<Value>(&text) else { continue };
        if v.get("status").and_then(Value::as_str) != Some("ok") {
            continue;
        }
        let token = v.get("token").and_then(Value::as_str).unwrap_or("");
        let handle = clean_handle(v.get("handle").and_then(Value::as_str).unwrap_or(""));
        if token.len() == 64 && is_handle(&handle) {
            let mut s = shared.lock().unwrap();
            s.cfg.insert("token".into(), json!(token));
            s.cfg.insert("handle".into(), json!(handle));
            s.cfg.remove("noAuto");
            if s.cfg.get("mode").and_then(Value::as_str).is_none() {
                s.cfg.insert("mode".into(), json!("card"));
            }
            let _ = sys::save_config(&s.cfg);
            s.dirty = true;
            s.link = String::new();
            s.linkcode = String::new();
            s.notice = String::new();
            return;
        }
    }
    shared.lock().unwrap().linkcode = String::new();
    set_link(shared, "That link expired. Press Connect to try again.");
}

fn disconnect(shared: &Arc<Mutex<Shared>>) {
    let token = {
        let mut s = shared.lock().unwrap();
        let t = s.cfg.get("token").and_then(Value::as_str).unwrap_or("").to_string();
        s.cfg.remove("token");
        s.cfg.remove("handle");
        s.cfg.insert("noAuto".into(), json!(true));
        let _ = sys::save_config(&s.cfg);
        s.dirty = true;
        s.link = String::new();
        s.notice = String::new();
        t
    };
    if token.len() == 64 {
        std::thread::spawn(move || {
            let _ = sys::http_post("https://api.kiss.red/v1/public/presence-link/revoke", Some(&token), "{}", 15);
        });
    }
}

fn verify_token(shared: &Arc<Mutex<Shared>>) {
    let token = shared.lock().unwrap().cfg.get("token").and_then(Value::as_str).unwrap_or("").to_string();
    if token.len() != 64 {
        return;
    }
    let Some((status, body)) = sys::http_get_auth("https://api.kiss.red/v1/public/presence-me", &token, 15) else { return };
    let mut s = shared.lock().unwrap();
    if status == 401 {
        s.cfg.remove("token");
        let _ = sys::save_config(&s.cfg);
        s.dirty = true;
        s.notice = "This app was disconnected on kiss.red. Press Connect to link it again.".into();
    } else if status == 200 {
        let h = serde_json::from_str::<Value>(&body).ok().and_then(|v| v.get("handle").and_then(Value::as_str).map(clean_handle)).unwrap_or_default();
        if is_handle(&h) && s.cfg.get("handle").and_then(Value::as_str) != Some(h.as_str()) {
            s.cfg.insert("handle".into(), json!(h));
            let _ = sys::save_config(&s.cfg);
            s.dirty = true;
        }
    }
}

fn lookup_handle(shared: &Arc<Mutex<Shared>>, discord_id: &str) {
    let url = format!("https://api.kiss.red/v1/public/presence-card-by-discord/{discord_id}");
    let found = sys::http_get(&url, 8).filter(|(code, _)| *code == 200).and_then(|(_, body)| serde_json::from_str::<Value>(&body).ok()).and_then(|v| v.get("handle").and_then(Value::as_str).map(clean_handle)).filter(|h| is_handle(h));
    let mut s = shared.lock().unwrap();
    match found {
        Some(h) => {
            s.cfg.insert("handle".into(), json!(h));
            s.cfg.insert("mode".into(), json!("card"));
            let _ = sys::save_config(&s.cfg);
            s.dirty = true;
            s.notice = format!("Found your account: kiss.red/{h}");
        }
        None => s.notice = "No kiss.red account is linked to this Discord account, or your card is switched off in Studio. Press Connect to link it.".into(),
    }
}

fn run(shared: Arc<Mutex<Shared>>) {
    {
        let sh = shared.clone();
        std::thread::spawn(move || verify_token(&sh));
    }
    let latest: Arc<Mutex<Option<Track>>> = Arc::new(Mutex::new(None));
    let mut media_started = false;
    let started_at = now_ms();
    let client_id = {
        let s = shared.lock().unwrap();
        let id = s.cfg.get("clientId").and_then(Value::as_str).unwrap_or("").to_string();
        if is_client_id(&id) { id } else { DEFAULT_CLIENT_ID.to_string() }
    };
    let mut discord = ipc::Discord::new(&client_id);
    let mut card: Option<Card> = None;
    let mut cards: Vec<Card> = Vec::new();
    let mut rot: (usize, Instant) = (0, Instant::now());
    let mut card_state = String::new();
    let mut card_at: Option<Instant> = None;
    let mut sent_key = String::new();
    let mut pinged_day = 0i64;
    let mut name_mode = 0u8;
    let mut awaiting_name: Option<String> = None;
    let mut sent_start = 0i64;
    let mut sent_at: Option<Instant> = None;
    let mut sent_clear = true;
    let mut last_handle = String::new();
    let mut auto_tried = false;

    loop {
        let (cfg, quit, dirty, want_connect, want_disconnect) = {
            let mut s = shared.lock().unwrap();
            let d = s.dirty;
            s.dirty = false;
            let c = std::mem::take(&mut s.connect);
            let x = std::mem::take(&mut s.disconnect);
            (s.cfg.clone(), s.quit, d, c, x)
        };
        if want_connect {
            start_link(&shared);
        }
        if want_disconnect {
            disconnect(&shared);
        }
        if quit {
            if discord.ready() {
                discord.set_activity(None);
            }
            sleep(Duration::from_millis(300));
            std::process::exit(0);
        }
        let text = |k: &str| cfg.get(k).and_then(Value::as_str).unwrap_or("").to_string();
        let handle = text("handle");
        let mode = match text("mode").as_str() {
            m @ ("music" | "auto") => m.to_string(),
            _ => "card".to_string(),
        };
        if mode != "card" && !media_started {
            media_started = true;
            sys::start_media_watcher(latest.clone());
        }
        if dirty || handle != last_handle {
            card_at = None;
            last_handle = handle.clone();
        }

        if !discord.ready() {
            if discord.connect() {
                sent_key.clear();
                sent_clear = false;
            }
        } else if !discord.pump() {
            sent_key.clear();
        }
        shared.lock().unwrap().discord = discord.ready();
        let requested = {
            let mut s = shared.lock().unwrap();
            std::mem::take(&mut s.lookup)
        };
        let known = mode == "music" || is_handle(&handle);
        let no_auto = cfg.get("noAuto").and_then(Value::as_bool).unwrap_or(false);
        if discord.ready() && !discord.user_id.is_empty() && !no_auto && (requested || (!known && !auto_tried)) {
            auto_tried = true;
            lookup_handle(&shared, &discord.user_id);
        }

        if cfg.get("kind").is_none() {
            if let Some(c) = card.as_ref() {
                let mut s = shared.lock().unwrap();
                s.cfg.insert("kind".into(), json!(kind_name(c.kind)));
                let _ = sys::save_config(&s.cfg);
            }
        }
        let game = cfg.get("gameMode").and_then(Value::as_bool).unwrap_or(false) && sys::fullscreen_app_running();
        let desired = if game { None } else { pick(&cfg, &mode, &handle, &latest, &mut cards, &mut card, &mut rot, &mut card_state, &mut card_at, started_at, name_mode != 2) };
        {
            let mut s = shared.lock().unwrap();
            s.card = card_state.clone();
            s.card_info = card.as_ref().map(|c| json!({"title": c.title, "bio": c.bio, "large": c.large, "small": c.small, "kind": c.kind, "extra": c.extra})).unwrap_or(Value::Null);
            s.cards_info = Value::Array(cards.iter().map(|c| json!({"slot": c.slot, "name": if c.name.is_empty() { format!("Card {}", c.slot + 1) } else { c.name.clone() }, "title": c.title})).collect());
            s.active_slot = card.as_ref().map(|c| c.slot).unwrap_or(0);
            s.showing = desired.as_ref().map(|d| d.label.clone()).unwrap_or_default();
        }
        if discord.ready() {
            discord.pump();
            if discord.answered {
                if let Some(want) = awaiting_name.take() {
                    if discord.rejected || discord.seen_name.as_deref() != Some(want.as_str()) {
                        sys::log(&format!("Discord ignored the custom name (saw {:?}), putting the address on the second line", discord.seen_name));
                        name_mode = 2;
                        sent_key.clear();
                    } else if name_mode == 0 {
                        sys::log("Discord accepted the custom name");
                        name_mode = 1;
                    }
                }
                discord.answered = false;
            }
            match desired {
                None => {
                    if !sent_clear && sent_at.map(|t| t.elapsed() >= MIN_GAP).unwrap_or(true) {
                        discord.set_activity(None);
                        sent_clear = true;
                        sent_key.clear();
                        sent_at = Some(Instant::now());
                    }
                }
                Some(d) => {
                    let same = d.key == sent_key && (d.start - sent_start).abs() < DRIFT_MS;
                    let gap_ok = sent_at.map(|t| t.elapsed() >= MIN_GAP).unwrap_or(true);
                    if !same && gap_ok && discord.set_activity(Some(&d.activity)) {
                        if d.key.starts_with("c|") {
                            sys::log(&format!("card sent: {}", d.activity));
                            let today = logic::today_days();
                            let token = cfg.get("token").and_then(Value::as_str).unwrap_or("").to_string();
                            if pinged_day != today && token.len() == 64 {
                                pinged_day = today;
                                std::thread::spawn(move || sys::ping_card_day(&token));
                            }
                        }
                        awaiting_name = d.activity.get("name").and_then(Value::as_str).map(|s| s.to_string());
                        sent_key = d.key;
                        sent_start = d.start;
                        sent_at = Some(Instant::now());
                        sent_clear = false;
                    }
                }
            }
        }
        sleep(POLL);
    }
}

#[allow(clippy::too_many_arguments)]
fn pick(
    cfg: &serde_json::Map<String, Value>,
    mode: &str,
    handle: &str,
    latest: &Arc<Mutex<Option<Track>>>,
    cards: &mut Vec<Card>,
    card: &mut Option<Card>,
    rot: &mut (usize, Instant),
    card_state: &mut String,
    card_at: &mut Option<Instant>,
    started_at: i64,
    custom_name: bool,
) -> Option<Desired> {
    let text = |k: &str| cfg.get(k).and_then(Value::as_str).unwrap_or("").to_string();
    let flag = |k: &str, d: bool| cfg.get(k).and_then(Value::as_bool).unwrap_or(d);
    if mode != "card" {
        let filter = text("appFilter").to_lowercase();
        if let Some(t) = latest.lock().unwrap().clone() {
            if t.playing && !t.title.is_empty() && (filter.is_empty() || t.app.to_lowercase().contains(&filter)) {
                let label = if t.artist.is_empty() { t.title.clone() } else { format!("{} - {}", t.artist, t.title) };
                let cover = if flag("cover", true) { find_cover(&t.title, &t.artist) } else { None };
                let activity = build_music_activity(&t, cover.as_deref(), flag("progressBar", false), now_ms(), handle);
                return Some(Desired { key: format!("m|{}|{}|{}", t.app, t.title, t.artist), start: now_ms() - (t.pos * 1000.0) as i64, label, activity });
            }
        }
        if mode == "music" {
            return None;
        }
    }
    if !is_handle(handle) {
        return None;
    }
    if card_at.map(|t| t.elapsed() >= CARD_POLL).unwrap_or(true) {
        match fetch_card(handle) {
            Some(list) => {
                *card_state = if list.is_empty() { "off".into() } else { "ok".into() };
                *cards = list;
                *card_at = Some(Instant::now());
            }
            None => {
                *card_state = "offline".into();
                *card_at = Some(Instant::now() - CARD_POLL + Duration::from_secs(10));
            }
        }
    }
    if cards.is_empty() {
        *card = None;
        return None;
    }
    let rotate = cfg.get("rotate").and_then(Value::as_u64).unwrap_or(0);
    let idx = if rotate >= 30 && cards.len() > 1 {
        if rot.1.elapsed() >= Duration::from_secs(rotate) {
            rot.0 = (rot.0 + 1) % cards.len();
            rot.1 = Instant::now();
        }
        rot.0 % cards.len()
    } else {
        let now = sys::local_minutes();
        let timed = now.and_then(|n| cards.iter().position(|c| c.sched.map(|s| in_sched(s, n)).unwrap_or(false)));
        let want = cfg.get("slot").and_then(Value::as_u64).unwrap_or(0) as u32;
        match timed.or_else(|| cards.iter().position(|c| c.slot == want && c.sched.is_none())).or_else(|| cards.iter().position(|c| c.sched.is_none())) {
            Some(i) => i,
            None => {
                *card = None;
                return None;
            }
        }
    };
    *card = Some(cards[idx].clone());
    let mut c = cards[idx].clone();
    if let Some(k) = kind_num(&text("kind")) {
        c.kind = k;
    }
    let c = &c;
    Some(Desired { key: format!("c|{custom_name}|{c:?}"), start: started_at, label: format!("your card ({})", c.title), activity: build_card_activity(c, started_at, custom_name) })
}

fn fetch_card(handle: &str) -> Option<Vec<Card>> {
    let (status, body) = sys::http_get(&format!("{API_ORIGIN}/v1/public/presence-card/{}", percent_encode(handle)), 5)?;
    match status {
        404 => Some(Vec::new()),
        200 => Some(serde_json::from_str::<Value>(&body).ok().map(|v| parse_cards(&v)).unwrap_or_default()),
        _ => None,
    }
}

fn find_cover(title: &str, artist: &str) -> Option<String> {
    use std::collections::HashMap;
    use std::sync::OnceLock;
    static CACHE: OnceLock<Mutex<HashMap<String, Option<String>>>> = OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    let key = format!("{}|{}", norm(artist), norm(title));
    if let Some(hit) = cache.lock().unwrap().get(&key) {
        return hit.clone();
    }
    let found = lookup_cover(title, artist);
    let mut c = cache.lock().unwrap();
    if c.len() > 200 {
        c.clear();
    }
    c.insert(key, found.clone());
    found
}

fn lookup_cover(title: &str, artist: &str) -> Option<String> {
    let term = percent_encode(format!("{artist} {title}").trim());
    let (status, body) = sys::http_get(&format!("https://itunes.apple.com/search?media=music&entity=song&limit=5&term={term}"), 4)?;
    if status != 200 {
        return None;
    }
    let v: Value = serde_json::from_str(&body).ok()?;
    pick_cover(v.get("results")?, title, artist)
}

#[cfg(test)]
mod tests;
