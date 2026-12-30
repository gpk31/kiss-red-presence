use serde_json::{json, Map, Value};

pub const API_ORIGIN: &str = "https://api.kiss.red";
pub const DEFAULT_CLIENT_ID: &str = "1587724861566877708";

pub fn clip(s: &str, max: usize) -> String {
    let cleaned: String = s.chars().map(|c| if (c as u32) < 0x20 || c as u32 == 0x7f { ' ' } else { c }).collect();
    let t = cleaned.trim();
    if t.chars().count() > max {
        let mut out: String = t.chars().take(max - 1).collect();
        out.push('\u{2026}');
        out
    } else {
        t.to_string()
    }
}

pub fn at_least_2(s: &str) -> String {
    if s.chars().count() >= 2 {
        s.to_string()
    } else {
        format!("{s}\u{200b}")
    }
}

pub fn norm(s: &str) -> String {
    let mut out = String::new();
    let mut space = true;
    for c in s.to_lowercase().chars() {
        if c.is_alphanumeric() {
            out.push(c);
            space = false;
        } else if !space {
            out.push(' ');
            space = true;
        }
    }
    out.trim().to_string()
}

pub fn is_handle(s: &str) -> bool {
    let n = s.len();
    (2..=32).contains(&n) && s.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'.' || b == b'-')
}

pub fn is_client_id(s: &str) -> bool {
    (17..=20).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_digit())
}

pub fn parse_link(arg: &str) -> Option<String> {
    let h = clean_handle(arg.strip_prefix("kiss-red://connect?user=")?);
    is_handle(&h).then_some(h)
}

pub fn clean_handle(s: &str) -> String {
    let t = s.trim().to_lowercase();
    let t = t.trim_start_matches("https://").trim_start_matches("http://").trim_start_matches("www.");
    let t = t.strip_prefix("kiss.red").unwrap_or(t);
    t.trim_matches('/').to_string()
}


#[derive(Clone, Debug, Default, PartialEq)]
pub struct Track {
    pub playing: bool,
    pub app: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub pos: f64,
    pub dur: f64,
}

pub fn parse_media_line(line: &str) -> Option<Track> {
    let v: Value = serde_json::from_str(line).ok()?;
    if !v.is_object() || v.get("error").is_some() {
        return None;
    }
    let s = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or("").trim().to_string();
    let n = |k: &str| v.get(k).and_then(Value::as_f64).unwrap_or(0.0).max(0.0);
    let title = s("title");
    if title.is_empty() {
        return Some(Track::default());
    }
    Some(Track { playing: n("status") == 4.0, app: s("app"), title, artist: s("artist"), album: s("album"), pos: n("pos"), dur: n("dur") })
}

pub fn parse_tab_line(line: &str, mac: bool, div: f64) -> Option<Track> {
    let mut f: Vec<&str> = line.split('\t').collect();
    if mac {
        if f.len() < 6 {
            return Some(Track::default());
        }
        f.insert(0, "Playing");
    }
    if f.len() < 7 || f[2].trim().is_empty() {
        return Some(Track::default());
    }
    let num = |s: &str| s.trim().replace(',', ".").parse::<f64>().unwrap_or(0.0).max(0.0) / div;
    Some(Track {
        playing: f[0].trim().eq_ignore_ascii_case("playing"),
        app: f[1].trim().to_string(),
        title: f[2].trim().to_string(),
        artist: f[3].trim().to_string(),
        album: f[4].trim().to_string(),
        pos: num(f[5]),
        dur: num(f[6]),
    })
}

pub fn pick_cover(results: &Value, title: &str, artist: &str) -> Option<String> {
    let t = norm(title);
    let first = norm(artist).split(' ').next().unwrap_or("").to_string();
    for r in results.as_array()? {
        let art = r.get("artworkUrl100").and_then(Value::as_str).unwrap_or("");
        if art.is_empty() {
            continue;
        }
        let tn = norm(r.get("trackName").and_then(Value::as_str).unwrap_or(""));
        if !tn.contains(&t) && !t.contains(&tn) {
            continue;
        }
        if !first.is_empty() && !norm(r.get("artistName").and_then(Value::as_str).unwrap_or("")).contains(&first) {
            continue;
        }
        let url = resize_art(art);
        if let Some(rest) = url.strip_prefix("https://") {
            let host = rest.split('/').next().unwrap_or("");
            if host.ends_with(".mzstatic.com") && !host.contains('@') && !host.contains(':') {
                return Some(url);
            }
        }
    }
    None
}

fn resize_art(url: &str) -> String {
    if let Some(i) = url.rfind('/') {
        let (head, file) = url.split_at(i + 1);
        if let Some(j) = file.find("bb.") {
            let dims = &file[..j];
            if dims.contains('x') && dims.bytes().all(|b| b.is_ascii_digit() || b == b'x') {
                return format!("{head}512x512{}", &file[j..]);
            }
        }
    }
    url.to_string()
}

pub fn build_music_activity(t: &Track, cover: Option<&str>, progress_bar: bool, now_ms: i64, handle: &str) -> Value {
    let start = now_ms - (t.pos * 1000.0) as i64;
    let mut ts = json!({"start": start});
    if progress_bar && t.dur > 0.0 {
        ts["end"] = json!(start + (t.dur * 1000.0) as i64);
    }
    let mut a = json!({"type": 2, "details": at_least_2(&clip(&t.title, 128)), "timestamps": ts});
    if !t.artist.is_empty() {
        a["state"] = json!(at_least_2(&clip(&t.artist, 128)));
    }
    if is_handle(handle) {
        a["name"] = json!(format!("kiss.red/{handle}"));
        a["buttons"] = json!([{"label": visit_label(handle), "url": format!("https://kiss.red/{handle}")}]);
    }
    if let Some(c) = cover {
        a["assets"] = json!({"large_image": c});
        if !t.album.is_empty() {
            a["assets"]["large_text"] = json!(at_least_2(&clip(&t.album, 128)));
        }
    }
    a
}


#[derive(Clone, Debug, PartialEq)]
pub struct Card {
    pub handle: String,
    pub kind: u32,
    pub title: String,
    pub bio: String,
    pub large: String,
    pub small: String,
    pub slot: u32,
    pub name: String,
    pub btn_label: String,
    pub btn_url: String,
    pub sched: Option<(u32, u32)>,
    pub extra: String,
    pub partner: String,
}

fn is_media_url(u: &str) -> bool {
    let Some(rest) = u.strip_prefix("https://media.kiss.red/u/") else { return false };
    let mut parts = rest.splitn(2, '/');
    let (id, file) = (parts.next().unwrap_or(""), parts.next().unwrap_or(""));
    if id.is_empty() || !id.bytes().all(|b| b.is_ascii_digit()) {
        return false;
    }
    let file = file.strip_prefix("pc_large-").or_else(|| file.strip_prefix("pc_small-")).unwrap_or("");
    let Some((hex, ext)) = file.split_once('.') else { return false };
    hex.len() == 16 && hex.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)) && matches!(ext, "png" | "jpg" | "webp")
}

fn card_from(v: &Value, handle: &str) -> Option<Card> {
    let s = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or("");
    if !is_handle(handle) {
        return None;
    }
    let title = clip(s("title"), 60);
    if title.chars().count() < 2 {
        return None;
    }
    let kind = match s("kind") {
        "playing" => 0,
        "watching" => 3,
        "competing" => 5,
        _ => 2,
    };
    let keep = |u: &str| if is_media_url(u) { u.to_string() } else { String::new() };
    let btn_label = clip(s("btn_label"), 32);
    let btn_url = s("btn_url");
    let (btn_label, btn_url) = if btn_label.chars().count() >= 2 && btn_url.starts_with("https://") && btn_url.len() <= 256 && !btn_url.chars().any(|c| c.is_control() || c == ' ') {
        (btn_label, btn_url.to_string())
    } else {
        (String::new(), String::new())
    };
    Some(Card {
        handle: handle.to_string(),
        kind,
        title,
        bio: clip_lines(&clean_bio(s("bio")), BIO_MAX),
        large: keep(s("large_url")),
        small: keep(s("small_url")),
        slot: v.get("slot").and_then(Value::as_u64).unwrap_or(0).min(9) as u32,
        name: clip(s("name"), 20),
        btn_label,
        btn_url,
        sched: parse_sched(s("sched")),
        extra: String::new(),
        partner: String::new(),
    })
}

pub fn parse_sched(s: &str) -> Option<(u32, u32)> {
    let (a, b) = s.split_once('-')?;
    let t = |x: &str| -> Option<u32> {
        let (h, m) = x.split_once(':')?;
        let (h, m): (u32, u32) = (h.parse().ok()?, m.parse().ok()?);
        if h < 24 && m < 60 { Some(h * 60 + m) } else { None }
    };
    let (from, to) = (t(a)?, t(b)?);
    if from == to { None } else { Some((from, to)) }
}

pub fn in_sched(sched: (u32, u32), now: u32) -> bool {
    let (from, to) = sched;
    if from < to { now >= from && now < to } else { now >= from || now < to }
}

pub fn parse_card(v: &Value) -> Option<Card> {
    card_from(v, v.get("handle").and_then(Value::as_str).unwrap_or(""))
}

pub fn parse_cards(v: &Value) -> Vec<Card> {
    let handle = v.get("handle").and_then(Value::as_str).unwrap_or("");
    let mut out: Vec<Card> = match v.get("cards").and_then(Value::as_array) {
        Some(list) if !list.is_empty() => list.iter().take(5).filter_map(|c| card_from(c, handle)).collect(),
        _ => parse_card(v).into_iter().collect(),
    };
    out.sort_by_key(|c| c.slot);
    out.dedup_by_key(|c| c.slot);
    let views = v.get("views").and_then(Value::as_u64);
    let since = parse_date(v.get("together_since").and_then(Value::as_str).unwrap_or(""));
    let label = clip(v.get("together_label").and_then(Value::as_str).unwrap_or(""), 20);
    let extra = extras_line(views, since, &label, today_days());
    let partner = v.get("partner").and_then(|p| p.get("handle")).and_then(Value::as_str).filter(|h| is_handle(h)).unwrap_or("").to_string();
    for c in out.iter_mut() {
        c.extra = extra.clone();
        c.partner = partner.clone();
    }
    out
}

pub fn parse_date(s: &str) -> Option<i64> {
    let mut it = s.split('-');
    let (y, m, d) = (it.next()?.parse::<i64>().ok()?, it.next()?.parse::<i64>().ok()?, it.next()?.parse::<i64>().ok()?);
    if it.next().is_some() || !(2000..=2100).contains(&y) || !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    let y2 = if m <= 2 { y - 1 } else { y };
    let era = y2.div_euclid(400);
    let yoe = y2 - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    Some(era * 146097 + doe - 719468)
}

pub fn today_days() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| (d.as_secs() / 86400) as i64).unwrap_or(0)
}

fn with_commas(n: u64) -> String {
    let d = n.to_string();
    let mut out = String::new();
    for (i, ch) in d.chars().enumerate() {
        if i > 0 && (d.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

pub fn extras_line(views: Option<u64>, since: Option<i64>, label: &str, today: i64) -> String {
    let mut parts: Vec<String> = Vec::new();
    if let Some(s) = since {
        if today >= s {
            let n = (today - s) as u64;
            let label = if label.trim().is_empty() { "together" } else { label.trim() };
            parts.push(format!("{} {} {}", with_commas(n), if n == 1 { "day" } else { "days" }, label));
        }
    }
    if let Some(n) = views {
        parts.push(format!("{} {}", with_commas(n), if n == 1 { "view" } else { "views" }));
    }
    parts.join(" \u{b7} ")
}

pub fn kind_num(name: &str) -> Option<u32> {
    match name {
        "listening" => Some(2),
        "playing" => Some(0),
        "watching" => Some(3),
        "competing" => Some(5),
        _ => None,
    }
}

pub fn kind_name(n: u32) -> &'static str {
    match n {
        0 => "playing",
        3 => "watching",
        5 => "competing",
        _ => "listening",
    }
}

pub fn visit_label(handle: &str) -> String {
    let full = format!("visit kiss.red/{handle}");
    if full.chars().count() <= 32 { full } else { "visit my kiss.red".to_string() }
}

pub const DEFAULT_IMAGE: &str = "https://kiss.red/apple-touch-icon.png";

pub const HEAD_CHARS: usize = 40;
pub const BIO_MAX: usize = 170;

pub fn flat_bio(s: &str) -> String {
    let t: Vec<&str> = s.split('\n').map(|l| l.trim_end()).filter(|l| !l.is_empty()).collect();
    t.join(" ")
}

pub fn split_bio(bio: &str) -> (String, String) {
    let flat = flat_bio(bio);
    if flat.chars().count() <= HEAD_CHARS {
        return (flat, String::new());
    }
    let chars: Vec<char> = flat.chars().collect();
    let cut = (10..=HEAD_CHARS).rev().find(|&i| chars[i] == ' ').unwrap_or(HEAD_CHARS);
    let head: String = chars[..cut].iter().collect();
    let rest: String = chars[cut..].iter().collect::<String>().trim_start().to_string();
    (head.trim_end().to_string(), rest)
}

fn fit_words(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        return s.to_string();
    }
    let chars: Vec<char> = s.chars().collect();
    let cut = (max / 2..max).rev().find(|&i| chars[i] == ' ').unwrap_or(max - 1);
    let mut out: String = chars[..cut].iter().collect();
    out = out.trim_end().to_string();
    out.push('\u{2026}');
    out
}

pub fn build_card_activity(c: &Card, started_ms: i64, custom_name: bool) -> Value {
    let note = format!("kiss.red/{}", c.handle);
    let (head, rest) = split_bio(&c.bio);
    let mut a = if custom_name {
        let mut a = json!({"type": c.kind, "name": note, "details": at_least_2(&c.title), "status_display_type": 0, "timestamps": {"start": started_ms}});
        if !c.extra.is_empty() {
            a["state"] = json!(at_least_2(&clip(&c.extra, 128)));
        } else if !head.is_empty() {
            a["state"] = json!(at_least_2(&head));
        }
        a
    } else {
        json!({"type": c.kind, "details": at_least_2(&c.title), "state": note, "status_display_type": 1, "timestamps": {"start": started_ms}})
    };
    let mut assets = Map::new();
    assets.insert("large_image".into(), json!(if c.large.is_empty() { DEFAULT_IMAGE } else { c.large.as_str() }));
    let big = if !c.extra.is_empty() && !custom_name {
        let b = flat_bio(&c.bio);
        if b.is_empty() { c.extra.clone() } else { format!("{} \u{b7} {}", c.extra, b) }
    } else if custom_name && c.kind == 2 && c.extra.is_empty() {
        rest
    } else {
        flat_bio(&c.bio)
    };
    if !big.trim().is_empty() {
        assets.insert("large_text".into(), json!(at_least_2(&fit_words(&big, 128))));
    }
    if !c.small.is_empty() {
        assets.insert("small_image".into(), json!(c.small));
        assets.insert("small_text".into(), json!("kiss.red"));
    }
    if !assets.is_empty() {
        a["assets"] = Value::Object(assets);
    }
    let mut buttons = vec![json!({"label": visit_label(&c.handle), "url": format!("https://kiss.red/{}", c.handle)})];
    if !c.btn_url.is_empty() {
        buttons.push(json!({"label": c.btn_label, "url": c.btn_url}));
    } else if !c.partner.is_empty() {
        let l = format!("visit kiss.red/{}", c.partner);
        let l = if l.chars().count() <= 32 { l } else { "visit their kiss.red".to_string() };
        buttons.push(json!({"label": l, "url": format!("https://kiss.red/{}", c.partner)}));
    }
    a["buttons"] = Value::Array(buttons);
    a
}

pub fn percent_encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

pub fn clean_bio(raw: &str) -> String {
    let t = raw.replace("\r\n", "\n").replace('\r', "\n");
    let t: String = t.chars().map(|c| if c == '\n' || !c.is_control() { c } else { ' ' }).collect();
    t.trim_start_matches('\n').trim_end().lines().take(12).collect::<Vec<_>>().join("\n")
}

pub fn fit_lines(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        return s.to_string();
    }
    let mut out = String::new();
    for line in s.split('\n') {
        let add = if out.is_empty() { line.chars().count() } else { line.chars().count() + 1 };
        if out.chars().count() + add > max {
            break;
        }
        if !out.is_empty() {
            out.push('\n');
        }
        out.push_str(line);
    }
    if out.is_empty() { clip_lines(s, max) } else { out }
}

pub fn clip_lines(s: &str, max: usize) -> String {
    if s.chars().count() > max {
        let mut out: String = s.chars().take(max - 1).collect();
        out.push('\u{2026}');
        out
    } else {
        s.to_string()
    }
}
