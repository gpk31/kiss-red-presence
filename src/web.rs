use serde_json::{json, Map, Value};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use crate::logic::{clean_handle, clip, is_handle};
use crate::sys;


#[derive(Default)]
pub struct Shared {
    pub cfg: Map<String, Value>,
    pub discord: bool,
    pub showing: String,
    pub card: String,
    pub dirty: bool,
    pub quit: bool,
    pub lookup: bool,
    pub notice: String,
}

const ICON_B64: &str = include_str!("../assets/icon-64.b64");

pub fn page_html() -> String {
    PAGE.replace("{{VERSION}}", env!("CARGO_PKG_VERSION")).replace("{{ICON}}", ICON_B64)
}

pub fn handle(shared: &Arc<Mutex<Shared>>, path: &str, body: &str) -> (u16, String) {
    match path {
        "/api/status" => (200, status_json(shared).to_string()),
        "/api/autofind" => {
            {
                let mut s = shared.lock().unwrap();
                s.lookup = true;
                s.notice = "Looking for your kiss.red account...".into();
            }
            (200, status_json(shared).to_string())
        }
        "/api/quit" => {
            shared.lock().unwrap().quit = true;
            (200, "{\"ok\":true}".into())
        }
        "/api/config" => match save_settings(shared, body) {
            Ok(()) => (200, status_json(shared).to_string()),
            Err(msg) => (400, json!({"error": msg}).to_string()),
        },
        _ => (404, "{}".into()),
    }
}

fn status_json(shared: &Arc<Mutex<Shared>>) -> Value {
    let s = shared.lock().unwrap();
    let b = |k: &str, d: bool| s.cfg.get(k).and_then(Value::as_bool).unwrap_or(d);
    let t = |k: &str| s.cfg.get(k).and_then(Value::as_str).unwrap_or("").to_string();
    let mode = match t("mode").as_str() {
        m @ ("music" | "auto") => m.to_string(),
        _ => "card".to_string(),
    };
    json!({
        "version": env!("CARGO_PKG_VERSION"),
        "discord": s.discord,
        "showing": s.showing,
        "card": s.card,
        "handle": t("handle"),
        "mode": mode,
        "cover": b("cover", true),
        "progressBar": b("progressBar", false),
        "appFilter": t("appFilter"),
        "startup": b("startup", false),
        "packaged": sys::is_packaged(),
        "configured": mode == "music" || is_handle(&t("handle")),
        "notice": s.notice,
    })
}

fn save_settings(shared: &Arc<Mutex<Shared>>, body: &str) -> Result<(), String> {
    let v: Value = serde_json::from_str(body).map_err(|_| "Invalid request".to_string())?;
    let mode = match v.get("mode").and_then(Value::as_str).unwrap_or("card") {
        m @ ("card" | "music" | "auto") => m.to_string(),
        _ => return Err("Unknown mode".into()),
    };
    let handle = clean_handle(v.get("handle").and_then(Value::as_str).unwrap_or(""));
    if mode != "music" && !is_handle(&handle) {
        return Err("Type your kiss.red username (letters, numbers, dot, dash, underscore).".into());
    }
    let flag = |k: &str| v.get(k).and_then(Value::as_bool).unwrap_or(false);
    let startup = flag("startup");
    let mut s = shared.lock().unwrap();
    let was_startup = s.cfg.get("startup").and_then(Value::as_bool).unwrap_or(false);
    s.cfg.insert("handle".into(), json!(handle));
    s.cfg.insert("mode".into(), json!(mode));
    s.cfg.insert("cover".into(), json!(flag("cover")));
    s.cfg.insert("progressBar".into(), json!(flag("progressBar")));
    s.cfg.insert("appFilter".into(), json!(clip(v.get("appFilter").and_then(Value::as_str).unwrap_or(""), 40)));
    s.cfg.insert("startup".into(), json!(startup));
    if startup != was_startup || startup {
        sys::set_autostart(startup);
    }
    s.dirty = true;
    sys::save_config(&s.cfg).map_err(|_| "Could not save the settings".to_string())
}

const PAGE: &str = r##"<!DOCTYPE html>
<html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<title>kiss.red presence</title><link rel="icon" href="data:image/png;base64,{{ICON}}">
<style>
*{box-sizing:border-box}body{margin:0;background:#0b0b10;color:#ececf1;font:15px/1.5 system-ui,Segoe UI,sans-serif;display:flex;justify-content:center;padding:28px 16px}
main{width:100%;max-width:380px}h1{font-size:20px;margin:0 0 4px}h1 span{color:#cc97ab}.sub{color:#9a9aa8;margin:0 0 18px;font-size:13px}
.card{background:#14141c;border:1px solid #23232f;border-radius:14px;padding:16px;margin-bottom:14px}
.row{display:flex;gap:8px;flex-wrap:wrap;margin-bottom:10px}.chip{padding:4px 10px;border-radius:99px;background:#1d1d29;font-size:13px}.on{color:#5fd68a}.off{color:#ff8a8a}
.now{font-size:14px;color:#c9c9d6}label{display:block;font-size:13px;color:#9a9aa8;margin:12px 0 4px}
input[type=text],select{width:100%;padding:9px 11px;border-radius:9px;border:1px solid #2d2d3b;background:#0f0f16;color:#fff;font:inherit}
.pre{display:flex;align-items:center;border:1px solid #2d2d3b;border-radius:9px;background:#0f0f16}.pre span{padding-left:11px;color:#9a9aa8}.pre input{border:0;background:transparent}
.chk{display:flex;gap:8px;align-items:center;margin:10px 0;color:#ececf1;font-size:14px}
button{padding:9px 16px;border-radius:9px;border:0;background:#cc97ab;color:#1a1016;font:600 14px system-ui;cursor:pointer}button.g{background:#23232f;color:#ececf1}
a{color:#cc97ab}.msg{font-size:13px;margin-left:10px}.warn{background:#2a1d22;border-color:#4a2c36}
main{transform:translateY(14px);opacity:0;transition:transform .22s cubic-bezier(.2,.8,.2,1),opacity .18s ease}body.in main{transform:none;opacity:1}html,body{overflow-x:hidden}body{overflow-y:auto}
</style></head><body><main>
<h1><img src="data:image/png;base64,{{ICON}}" width="28" height="28" alt="" style="vertical-align:-7px;margin-right:8px;border-radius:7px"><span>kiss.red</span> presence <small style="color:#6c6c7a;font-weight:400">v{{VERSION}}</small></h1>
<p class="sub">Runs quietly in the background and shows your card in Discord. You can close this window.</p>
<div class="card warn" id="setup" hidden>Welcome! The app looks for your kiss.red account by itself. If it cannot find it, type your username below and press Save.<div class="msg" id="notice"></div><div style="margin-top:10px"><button class="g" id="auto">Use my linked Discord account</button> <a href="https://kiss.red/studio" target="_blank">Connect on kiss.red</a></div></div>
<div class="card"><div class="row"><span class="chip" id="cd">Discord: …</span><span class="chip" id="cc">Card: …</span></div><div class="now" id="now"></div></div>
<div class="card">
<label for="h">Your kiss.red username</label><div class="pre"><span>kiss.red/</span><input type="text" id="h" maxlength="40" autocomplete="off" spellcheck="false"></div>
<label for="m">What to show</label><select id="m"><option value="card">My card from Studio</option><option value="music">The music playing on this PC</option><option value="auto">Music while playing, my card otherwise</option></select>
<div class="chk"><input type="checkbox" id="c"><label for="c" style="margin:0;color:inherit">Find cover art for music (sends song and artist to Apple's public search)</label></div>
<div class="chk"><input type="checkbox" id="p"><label for="p" style="margin:0;color:inherit">Show a progress bar for music</label></div>
<div class="chk"><input type="checkbox" id="s"><label for="s" style="margin:0;color:inherit">Start when I sign in</label></div>
<label for="f">Only music from apps containing (optional)</label><input type="text" id="f" maxlength="40" placeholder="spotify">
<div style="margin-top:14px"><button id="save">Save</button><span class="msg" id="msg"></span></div></div>
<div class="card"><a href="https://kiss.red/studio" target="_blank" rel="noopener noreferrer">Design your card in Studio</a> (Rich presence tab) · <a href="https://github.com/gpk31/kiss-red-presence" target="_blank" rel="noopener noreferrer">Source code</a>
<div style="margin-top:12px"><button class="g" id="quit">Quit the app</button></div></div>
</main><script>
const pend={};let seq=0;
document.addEventListener('keydown',e=>{if(e.key==='Escape')window.ipc.postMessage(JSON.stringify({id:0,path:'/ui/hide',body:''}))});
addEventListener('load',()=>requestAnimationFrame(()=>document.body.classList.add('in')));
window.fetch=(url,o)=>new Promise(res=>{const id=++seq;pend[id]=res;window.ipc.postMessage(JSON.stringify({id,path:url,body:(o&&o.body)||""}))});
window.__r=(id,status,text)=>{const r=pend[id];delete pend[id];if(r)r({ok:status<300,status,json:async()=>JSON.parse(text)})};
const $=i=>document.getElementById(i);let filled=false;
function msg(t,bad){$("msg").textContent=t||"";$("msg").style.color=bad?"#ff8a8a":"#5fd68a"}
function show(s){
 $("cd").textContent="Discord: "+(s.discord?"connected":"not found (open the Discord app)");$("cd").className="chip "+(s.discord?"on":"off");
 const cm={ok:"your card is on",off:"your card is off in Studio",offline:"could not reach kiss.red","":"-"};
 $("cc").textContent="Card: "+(s.mode==="music"?"not used":cm[s.card]||"-");
 $("now").textContent=s.showing?"Showing now: "+s.showing:"Nothing shown right now.";
 $("setup").hidden=s.configured&&!s.notice;$("notice").textContent=s.notice||"";
 if(s.packaged&&!$("s").parentElement.hidden){$("s").parentElement.hidden=true;$("s").parentElement.insertAdjacentHTML("afterend","<div class=\"sub\">To start with Windows, turn this app on in Windows Settings → Apps → Startup.</div>")}
 if(!filled){filled=true;$("h").value=s.handle;$("m").value=s.mode;$("c").checked=s.cover;$("p").checked=s.progressBar;$("s").checked=s.startup||!s.configured;$("f").value=s.appFilter}
}
async function poll(){try{show(await (await fetch("/api/status")).json())}catch(e){$("cd").textContent="The app was closed";$("cd").className="chip off"}}
$("auto").onclick=async()=>{show(await (await fetch("/api/autofind",{method:"POST",body:"{}"})).json())};
$("save").onclick=async()=>{msg("Saving…");const r=await fetch("/api/config",{method:"POST",headers:{"Content-Type":"application/json"},body:JSON.stringify({handle:$("h").value,mode:$("m").value,cover:$("c").checked,progressBar:$("p").checked,startup:$("s").checked,appFilter:$("f").value})});const j=await r.json();if(!r.ok){msg(j.error||"Could not save",true)}else{msg("Saved.");show(j)}};
$("quit").onclick=async()=>{{await fetch("/api/quit",{method:"POST",body:"{}"});$("cd").textContent="The app was closed"}};
poll();setInterval(poll,2000);
</script></body></html>
"##;
