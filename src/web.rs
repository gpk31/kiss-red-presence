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
    pub card_info: Value,
    pub menu_failed: bool,
    pub dirty: bool,
    pub quit: bool,
    pub lookup: bool,
    pub connect: bool,
    pub disconnect: bool,
    pub link: String,
    pub linkcode: String,
    pub notice: String,
    pub update: String,
    pub cards_info: Value,
    pub active_slot: u32,
}

const ICON_B64: &str = include_str!("../assets/icon-64.b64");

pub fn page_html() -> String {
    PAGE.replace("{{VERSION}}", env!("CARGO_PKG_VERSION")).replace("{{ICON}}", ICON_B64)
}

pub fn menu_html() -> String {
    MENU.replace("{{ICON}}", ICON_B64)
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
        "/api/connect" => {
            let mut s = shared.lock().unwrap();
            s.connect = true;
            drop(s);
            (200, status_json(shared).to_string())
        }
        "/api/disconnect" => {
            let mut s = shared.lock().unwrap();
            s.disconnect = true;
            drop(s);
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
        "card_info": s.card_info,
        "kind": match t("kind").as_str() { k @ ("playing" | "watching" | "competing") => k.to_string(), _ => "listening".to_string() },
        "menu_failed": s.menu_failed,
        "handle": t("handle"),
        "verified": t("token").len() == 64,
        "link": s.link,
        "linkcode": s.linkcode,
        "mode": mode,
        "cover": b("cover", true),
        "progressBar": b("progressBar", false),
        "appFilter": t("appFilter"),
        "startup": b("startup", false),
        "autoUpdate": b("autoUpdate", true),
        "gameMode": b("gameMode", false),
        "windows": cfg!(windows),
        "packaged": sys::is_packaged(),
        "configured": mode == "music" || is_handle(&t("handle")),
        "notice": s.notice,
        "update": s.update,
        "cards": s.cards_info,
        "slot": s.active_slot,
        "rotate": t_u64(&s.cfg, "rotate"),
    })
}

fn t_u64(cfg: &Map<String, Value>, k: &str) -> u64 {
    cfg.get(k).and_then(Value::as_u64).unwrap_or(0)
}

fn save_settings(shared: &Arc<Mutex<Shared>>, body: &str) -> Result<(), String> {
    let v: Value = serde_json::from_str(body).map_err(|_| "Invalid request".to_string())?;
    let mode = match v.get("mode").and_then(Value::as_str).unwrap_or("card") {
        m @ ("card" | "music" | "auto") => m.to_string(),
        _ => return Err("Unknown mode".into()),
    };
    let kind = match v.get("kind").and_then(Value::as_str).unwrap_or("listening") {
        k @ ("listening" | "playing" | "watching" | "competing") => k.to_string(),
        _ => return Err("Unknown card type".into()),
    };
    let flag = |k: &str| v.get(k).and_then(Value::as_bool).unwrap_or(false);
    let startup = flag("startup");
    let mut s = shared.lock().unwrap();
    let was_startup = s.cfg.get("startup").and_then(Value::as_bool).unwrap_or(false);
    s.cfg.insert("mode".into(), json!(mode));
    s.cfg.insert("kind".into(), json!(kind));
    s.cfg.insert("cover".into(), json!(flag("cover")));
    s.cfg.insert("progressBar".into(), json!(flag("progressBar")));
    s.cfg.insert("appFilter".into(), json!(clip(v.get("appFilter").and_then(Value::as_str).unwrap_or(""), 40)));
    s.cfg.insert("startup".into(), json!(startup));
    let rotate = v.get("rotate").and_then(Value::as_u64).unwrap_or(0);
    s.cfg.insert("rotate".into(), json!(if rotate == 0 { 0 } else { rotate.clamp(30, 86400) }));
    s.cfg.insert("slot".into(), json!(v.get("slot").and_then(Value::as_u64).unwrap_or(0).min(9)));
    s.cfg.insert("gameMode".into(), json!(v.get("gameMode").and_then(Value::as_bool).unwrap_or(false)));
    s.cfg.insert("autoUpdate".into(), json!(v.get("autoUpdate").and_then(Value::as_bool).unwrap_or(true)));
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
*{box-sizing:border-box}html,body{margin:0;overflow-x:hidden;overflow-y:auto;scrollbar-width:none;background:#0a0a0f}::-webkit-scrollbar{display:none}
body{color:#ececf1;font:13px/1.4 system-ui,"Segoe UI",sans-serif;padding:14px 14px 12px;user-select:none;background:radial-gradient(120% 60% at 50% -10%,rgba(204,151,171,.16),transparent 60%),#0a0a0f}
main{transform:translateY(14px);opacity:0;transition:transform .26s cubic-bezier(.2,.8,.2,1),opacity .2s ease}body.in main{transform:none;opacity:1}
.top{display:flex;align-items:center;gap:8px;margin-bottom:12px}.top img{border-radius:7px}.top b{font-size:14px;letter-spacing:.2px}.top b i{font-style:normal;color:#cc97ab}.top .sp{flex:1}
.x{width:26px;height:26px;padding:0;border-radius:8px;background:transparent;color:#7d7d8c;font-size:13px;line-height:26px}.x:hover{background:#2a1d22;color:#ff9aa8}
.hero{position:relative;border-radius:18px;padding:14px;background:linear-gradient(160deg,#1a1a24,#12121a);border:1px solid #262633;box-shadow:0 10px 30px -12px rgba(204,151,171,.35),inset 0 1px 0 rgba(255,255,255,.04);overflow:hidden}
.hero:before{content:"";position:absolute;inset:-40% -20% auto auto;width:200px;height:200px;background:radial-gradient(circle,rgba(204,151,171,.28),transparent 65%);pointer-events:none}
.verb{font-size:11px;font-weight:700;color:#a4a4b4;letter-spacing:.3px;margin-bottom:10px;position:relative}.verb b{color:#fff}
.pv{display:flex;gap:12px;align-items:center;position:relative}
.art{position:relative;width:64px;height:64px;flex-shrink:0}.art .l{width:64px;height:64px;border-radius:12px;object-fit:cover;background:#23232f;display:block}.art .s{position:absolute;right:-5px;bottom:-5px;width:24px;height:24px;border-radius:50%;object-fit:cover;border:3px solid #14141c;background:#14141c}
.ph{width:64px;height:64px;border-radius:12px;background:linear-gradient(135deg,#2a2030,#1b1b26);display:grid;place-items:center;color:#cc97ab;font-weight:800;font-size:22px}
.tx{min-width:0;display:flex;flex-direction:column;gap:2px}.tx .t{font-size:15px;font-weight:700;color:#fff;overflow:hidden;text-overflow:ellipsis;white-space:nowrap}.tx .b{font-size:12px;color:#c4c4d0;overflow:hidden;text-overflow:ellipsis;white-space:nowrap}
.tx .btn{margin-top:6px;align-self:flex-start;font-size:11px;font-weight:600;padding:3px 9px;border-radius:99px;background:#2b2b38;color:#dcdce6}
.empty{position:relative;text-align:center;padding:6px 4px}.empty .h{font-size:14px;font-weight:700;color:#fff;margin-bottom:4px}.empty .d{color:#a4a4b4;font-size:12px;margin-bottom:10px}
.cta{display:inline-block;padding:8px 16px;border-radius:99px;background:#cc97ab;color:#1a1016;font-weight:700;font-size:12.5px;text-decoration:none;box-shadow:0 6px 18px -6px rgba(204,151,171,.7)}.cta:hover{filter:brightness(1.08)}
.stat{display:flex;align-items:center;gap:8px;margin:10px 2px 12px;font-size:12px;color:#b4b4c2}.dot{width:8px;height:8px;border-radius:50%;background:#ff7a8a;box-shadow:0 0 0 3px rgba(255,122,138,.15)}.dot.ok{background:#5fd68a;box-shadow:0 0 0 3px rgba(95,214,138,.16)}.dot.wait{background:#f0b36a;box-shadow:0 0 0 3px rgba(240,179,106,.15)}
.stat .sv{margin-left:auto;color:#5fd68a;opacity:0;transition:opacity .25s}.stat .sv.on{opacity:1}.stat .sv.bad{color:#ff8a8a}
.warn{margin-bottom:12px;padding:10px 12px;border-radius:12px;background:#2a1d22;border:1px solid #4a2c36;font-size:12px;color:#e8d0d6}.warn .row{margin-top:8px;display:flex;gap:10px;align-items:center;flex-wrap:wrap}
.sec{background:#101018;border:1px solid #222230;border-radius:16px;padding:12px}
.lab{font-size:11px;font-weight:600;color:#8b8b9a;margin:0 0 5px;letter-spacing:.3px}.lab+*{margin-bottom:12px}
.pre{display:flex;align-items:center;border:1px solid #2a2a38;border-radius:10px;background:#0b0b11;transition:border-color .15s,box-shadow .15s}.pre:focus-within{border-color:#cc97ab;box-shadow:0 0 0 3px rgba(204,151,171,.15)}.pre span{padding-left:11px;color:#6f6f80}
input[type=text]{width:100%;padding:8px 10px;border:0;background:transparent;color:#fff;font:inherit;outline:0;user-select:text}
.seg{position:relative;display:grid;grid-template-columns:repeat(3,1fr);gap:3px;padding:3px;border-radius:11px;background:#0b0b11;border:1px solid #2a2a38}
.seg button{position:relative;z-index:1;padding:7px 0;border-radius:8px;background:transparent;color:#9a9aa8;font:600 12px system-ui;border:0;cursor:pointer;transition:color .2s}.seg button.on{color:#1a1016}.chips{display:flex;flex-wrap:wrap;gap:6px;margin-top:6px}.chip{padding:6px 11px;border-radius:99px;border:1px solid #2a2a38;background:transparent;color:#a8a8b6;font:600 11.5px system-ui;cursor:pointer;transition:background .18s,color .18s,border-color .18s}.chip.on{background:#cc97ab;border-color:#cc97ab;color:#1a1016}.rotrow{display:flex;align-items:center;gap:8px;margin-top:8px;font-size:12px;color:#9a9aa8}.rotrow select{background:#0b0b11;color:#e6e6ee;border:1px solid #2a2a38;border-radius:8px;padding:4px 6px;font:12px system-ui}.pill{position:absolute;z-index:0;top:3px;bottom:3px;left:3px;width:calc((100% - 6px - 3px*(var(--n) - 1))/var(--n));border-radius:8px;background:#cc97ab;box-shadow:0 4px 12px -4px rgba(204,151,171,.7);transform:translateX(calc(var(--i)*(100% + 3px)));will-change:transform}.seg.ready .pill{transition:transform .26s cubic-bezier(.3,.9,.3,1)}.col{display:grid;grid-template-rows:0fr;opacity:0;transition:grid-template-rows .24s cubic-bezier(.3,.9,.3,1),opacity .2s}.col.open{grid-template-rows:1fr;opacity:1}.col>.ci{overflow:hidden;min-height:0}@media (prefers-reduced-motion:reduce){*{transition:none!important}}.seg button:not(.on):hover{color:#fff}
.kseg{grid-template-columns:repeat(4,1fr)}.kseg button{font-size:11px}#kindbox .cp{padding-bottom:6px}.hint{font-size:11.5px;color:#7d7d8c;margin-top:8px;min-height:1.4em;line-height:1.45}
.tg{display:flex;align-items:center;justify-content:space-between;gap:10px;padding:5px 0;font-size:12.5px;color:#d8d8e2;cursor:pointer}
.sw{position:relative;width:34px;height:20px;border-radius:99px;background:#2a2a38;transition:background .18s;flex-shrink:0}.sw:after{content:"";position:absolute;left:3px;top:3px;width:14px;height:14px;border-radius:50%;background:#fff;transition:transform .18s}.tg input{display:none}.tg input:checked+.sw{background:#cc97ab}.tg input:checked+.sw:after{transform:translateX(14px);background:#1a1016}
#mus .cp{margin-top:6px;padding-top:8px;border-top:1px solid #222230}#mus .pre{margin-top:6px}.acct{padding:5px 6px 5px 0}.acct .hn{flex:1;padding-left:0;color:#e6e6ee;font-weight:600;overflow:hidden;text-overflow:ellipsis;white-space:nowrap}.acct em{font-style:normal;font-size:11px;color:#6f6f80;padding:0 8px}.acct em.ok{color:#7bd88f}.mini{padding:6px 12px;border-radius:99px;background:#cc97ab;color:#1a1016;font:700 12px system-ui}.mini.ghost{background:#1c1c26;color:#c8c8d4;margin-left:6px}#lc[hidden]{display:none}#lc{margin:10px 0 16px}.acct+.hint{margin-bottom:6px}.lab{margin-top:14px}#lc span:first-child{padding:0 10px 0 12px;color:#6f6f80}#lc .hn{letter-spacing:.08em}
.foot{display:flex;align-items:center;gap:12px;margin:12px 2px 0;font-size:11.5px;color:#6f6f80}.foot a{color:#a8a8b8;text-decoration:none}.foot a:hover{color:#cc97ab}.foot .v{margin-left:auto}
button{font-family:inherit;cursor:pointer;border:0}
.tab[hidden]{display:none}.tab{animation:tin .2s ease}@keyframes tin{from{opacity:0;transform:translateY(6px)}to{opacity:1;transform:none}}
.tseg{margin:10px 0}.fld{margin-bottom:10px}.fld .lab{margin:0 0 4px}.fld.two{display:grid;grid-template-columns:1fr 1fr;gap:8px}.fld.two .lab{margin:0 0 4px}
.pre textarea{width:100%;min-height:58px;resize:none;padding:8px 10px;border:0;background:transparent;color:#fff;font:inherit;outline:0;user-select:text}
.pre input[type=date],.pre input[type=time]{width:100%;padding:7px 10px;border:0;background:transparent;color:#fff;font:inherit;outline:0;color-scheme:dark}
.cnt{font-size:10.5px;color:#6f6f80;text-align:right;margin-top:2px}.pic{display:flex;align-items:center;gap:10px}.pic img,.pic .nopic{width:44px;height:44px;border-radius:10px;object-fit:cover;background:#1c1c26;flex-shrink:0}.pic .nopic{display:grid;place-items:center;color:#555568;font-size:11px}.pic .bt{display:flex;gap:6px;flex-wrap:wrap}
.mini.line{background:#1c1c26;color:#d4d4de;margin-left:0}.mini.red{background:#2a1d22;color:#ff9aa8;margin-left:0}.row2{display:flex;gap:8px;align-items:center;margin-top:12px}.row2 .sp{flex:1}
.msg{font-size:11.5px;color:#f0b36a;margin:8px 0 0;min-height:1.3em}.msg.ok{color:#7bd88f}.pairbox{border:1px solid #2a2a38;border-radius:12px;padding:10px;background:#0b0b11}
</style></head><body><main id="m0">
<div class="top"><img src="data:image/png;base64,{{ICON}}" width="22" height="22" alt=""><b><i>kiss.red</i> presence</b><span class="sp"></span><button class="x" id="quit" title="Close this panel (the app keeps running; quit from the icon's right-click menu)">&#x2715;</button></div>
<div class="hint" id="notice" hidden style="color:#f0b36a;margin:0 0 10px"></div>
<div class="hero" id="hero"></div>
<div class="stat"><span class="dot" id="dot"></span><span id="st">…</span><span class="sv" id="sv">Saved</span></div>
<div class="sec" style="margin-bottom:10px">
<div class="lab">YOUR KISS.RED ACCOUNT</div><div class="pre acct"><span>kiss.red/</span><span id="hn" class="hn"></span><em id="vf"></em><button id="conn" class="mini">Connect</button><button id="disc" class="mini ghost">Disconnect</button></div><div class="hint" id="lk" hidden></div><div class="pre acct" id="lc" hidden><span>Code</span><span id="lcv" class="hn"></span><button id="lcp" class="mini ghost">Copy link</button></div></div>
<div class="seg tseg" id="tseg" style="--n:3"><i class="pill"></i><button data-t="card">Card</button><button data-t="extras">Extras</button><button data-t="set">Settings</button></div>
<div class="sec tab" id="t-card" hidden></div>
<div class="sec tab" id="t-extras" hidden></div>
<div class="sec tab" id="t-set" hidden>
<div class="lab">WHAT TO SHOW</div><div class="seg" id="seg" style="--n:3"><i class="pill"></i><button data-m="card">My card</button><button data-m="music">Music</button><button data-m="auto">Song + card</button></div>
<div class="hint" id="hint"></div>
<div id="kindbox" class="col"><div class="ci"><div class="cp"><div class="lab">CARD TYPE</div><div class="seg kseg" id="kseg" style="--n:4"><i class="pill"></i><button data-k="listening">Listening</button><button data-k="playing">Playing</button><button data-k="watching">Watching</button><button data-k="competing">Competing</button></div></div></div></div>
<div id="cardsbox" class="col"><div class="ci"><div class="cp"><div class="lab">YOUR CARDS</div><div class="chips" id="chips"></div><div class="rotrow" id="rotrow"><span>Switch every</span><select id="rot"><option value="60">1 minute</option><option value="300">5 minutes</option><option value="900">15 minutes</option><option value="3600">1 hour</option></select></div></div></div></div>
<div id="mus" class="col"><div class="ci"><div class="cp">
<label class="tg"><span>Find cover art</span><input type="checkbox" id="c"><i class="sw"></i></label>
<label class="tg"><span>Progress bar</span><input type="checkbox" id="p"><i class="sw"></i></label>
<div class="lab" style="margin-top:8px">ONLY MUSIC FROM APPS CONTAINING</div><div class="pre"><input type="text" id="f" maxlength="40" placeholder="spotify (optional)"></div>
</div></div></div>
<label class="tg" style="margin-top:6px"><span id="slab">Start when I sign in</span><input type="checkbox" id="s"><i class="sw"></i></label>
<label class="tg" id="glab" style="margin-top:6px"><span>Hide while a game is fullscreen</span><input type="checkbox" id="g"><i class="sw"></i></label>
<label class="tg" id="ulab" style="margin-top:6px"><span>Update by itself</span><input type="checkbox" id="u"><i class="sw"></i></label>
<div class="d" id="upd" style="margin-top:6px;color:#f0b36a" hidden></div>
</div>
<div class="foot"><a href="https://kiss.red/studio" target="_blank" rel="noopener noreferrer">kiss.red/studio</a><a href="#" id="ql" hidden>Quit</a><span class="v">v{{VERSION}}</span></div>
</main><script>
const pend={};let seq=0;
document.addEventListener('keydown',e=>{if(e.key==='Escape')window.ipc.postMessage(JSON.stringify({id:0,path:'/ui/hide',body:''}))});
addEventListener('load',()=>requestAnimationFrame(()=>document.body.classList.add('in')));
window.fetch=(url,o)=>new Promise(res=>{const id=++seq;pend[id]=res;window.ipc.postMessage(JSON.stringify({id,path:url,body:(o&&o.body)||""}))});
window.__r=(id,status,text)=>{const r=pend[id];delete pend[id];if(r)r({ok:status<300,status,json:async()=>JSON.parse(text)})};
const $=i=>document.getElementById(i);let mode="card",kind="listening",slot=0,rotate=0,filled=false,S=null,timer=0,svT=0;
const VERB={0:"Playing",2:"Listening to",3:"Watching",5:"Competing in"};
const HINT={card:"Shows the card you designed in Studio.",music:"Shows the song playing on this PC.",auto:"Your song while music plays, your card when nothing plays or it is paused."};
function el(t,c,x){const e=document.createElement(t);if(c)e.className=c;if(x!=null)e.textContent=x;return e}
function flag(t,bad){const v=$("sv");v.textContent=t;v.className="sv on"+(bad?" bad":"");clearTimeout(svT);if(!bad)svT=setTimeout(()=>v.className="sv",1400)}
function settings(){return{mode,kind,slot,rotate,cover:$("c").checked,progressBar:$("p").checked,startup:$("s").checked,autoUpdate:$("u").checked,gameMode:$("g").checked,appFilter:$("f").value}}
function queue(){clearTimeout(timer);timer=setTimeout(commit,550)}
async function commit(){timer=0;try{const r=await fetch("/api/config",{method:"POST",body:JSON.stringify(settings())});const j=await r.json();if(!r.ok){flag(j.error||"Could not save",true)}else{flag("Saved \u2713");render(j)}}catch(e){flag("Could not save",true)}}
function hero(s){
 const h=$("hero");h.textContent="";
 const info=s.card_info;
 if(s.mode==="music"){
  const e=el("div","empty");e.append(el("div","h",s.showing?"Now playing":"Waiting for music"),el("div","d",s.showing?s.showing.replace(/^music: ?/i,""):"Play something on this PC and it appears in Discord."));h.append(e);return}
 if(s.card==="ok"&&info){
  const v=el("div","verb");v.append(document.createTextNode((VERB[info.kind]||"Listening to")+" "));v.append(el("b",null,"kiss.red/"+s.handle));h.append(v);
  const pv=el("div","pv"),art=el("div","art");
  if(/^https:\/\/media\.kiss\.red\//.test(info.large)){const i=el("img","l");i.alt="";i.src=info.large;art.append(i)}else art.append(el("div","ph","k."));
  if(/^https:\/\/media\.kiss\.red\//.test(info.small)){const i=el("img","s");i.alt="";i.src=info.small;art.append(i)}
  const flat=(info.bio||"").split("\n").map(x=>x.trim()).filter(Boolean).join(" ");
  let head=flat;if([...flat].length>40){const ch=[...flat];let cut=40;for(let i=40;i>=10;i--){if(ch[i]===" "){cut=i;break}}head=ch.slice(0,cut).join("").trim()}
  const line=info.extra||head;
  const lbl="visit kiss.red/"+s.handle;
  const tx=el("div","tx");tx.append(el("div","t",info.title));if(line)tx.append(el("div","b",line));tx.append(el("div","btn",lbl.length<=32?lbl:"visit my kiss.red"));
  pv.append(art,tx);h.append(pv);return}
 const e=el("div","empty");
 if(s.card==="off"){e.append(el("div","h","Your card is off"),el("div","d","Turn it on in Studio and it shows up in Discord."));const a=el("a","cta","Turn it on in Studio");a.href="https://kiss.red/studio";a.target="_blank";a.rel="noopener noreferrer";e.append(a)}
 else if(s.card==="offline"){e.append(el("div","h","Cannot reach kiss.red"),el("div","d","Check your internet connection. I keep trying."))}
 else{e.append(el("div","h","Not connected"),el("div","d","Press Connect in the account box below and confirm on kiss.red."))}
 h.append(e)}
function render(s){
 S=s;
 const ok=s.discord&&s.showing;$("dot").className="dot "+(ok?"ok":s.discord?"wait":"");
 $("st").textContent=!s.discord?"Discord not found. Open the Discord app.":ok?"Live in Discord":s.mode==="music"?"Ready, waiting for music":s.card==="off"?"Discord found, your card is off":s.card==="offline"?"Discord found, kiss.red unreachable":"Discord found";
 $("notice").hidden=!s.notice;$("notice").textContent=s.notice||"";
 hero(s);
 if(!!s.verified!==ED.v&&tab!==""){ED.v=!!s.verified;ED.card=null;if(tab!=="set")edLoad()}
 $("hn").textContent=s.handle||"not connected";$("vf").textContent=s.handle?(s.verified?"connected":"not confirmed"):"";$("vf").className=s.verified?"ok":"";
 $("lcp").onclick=()=>{const u=$("lcp").dataset.u;if(!u)return;const done=()=>{$("lcp").textContent="Copied";setTimeout(()=>{$("lcp").textContent="Copy link"},1500)};if(navigator.clipboard)navigator.clipboard.writeText(u).then(done,()=>{});else done()};
 $("conn").style.display=s.verified||s.linkcode?"none":"";$("disc").style.display=s.handle||s.verified?"":"none";
 const lcv=s.linkcode||"";$("lc").hidden=!lcv;$("lcv").textContent=lcv?(lcv.slice(0,4)+"-"+lcv.slice(4)).toUpperCase():"";$("lcp").dataset.u=lcv?"https://kiss.red/studio?link="+lcv:"";
 const lk=s.link||(s.handle&&!s.verified?"Press Connect and confirm on kiss.red. Your card keeps working meanwhile, but the 30-day badge needs this.":"");$("lk").hidden=!lk;$("lk").textContent=lk;
 if(!filled){filled=true;slot=s.slot||0;rotate=s.rotate||0;mode=s.mode;kind=s.kind||"listening";$("c").checked=s.cover;$("p").checked=s.progressBar;$("s").checked=s.startup||!s.configured;$("u").checked=s.autoUpdate;$("g").checked=s.gameMode;$("glab").style.display=s.windows?"flex":"none";$("f").value=s.appFilter;
  if(s.packaged){$("ulab").style.display="none";$("s").closest("label").style.display="none";$("hint").dataset.pk="1"}}

 for(const b of $("seg").querySelectorAll("button"))b.classList.toggle("on",b.dataset.m===mode);
 $("mus").classList.toggle("open",mode!=="card");
 $("kindbox").classList.toggle("open",mode!=="music");for(const b of $("kseg").querySelectorAll("button"))b.classList.toggle("on",b.dataset.k===kind);slide();
 chips(s);$("ql").hidden=!s.menu_failed;$("upd").hidden=!s.update;$("upd").textContent=s.update||"";
 $("hint").textContent=HINT[mode]+($("hint").dataset.pk?" To start with Windows, turn this app on in Windows Settings > Apps > Startup.":"");
 fit()}
function chips(s){const list=s.cards||[],box=$("chips");$("cardsbox").classList.toggle("open",mode!=="music"&&list.length>1);
 const sig=JSON.stringify([list,rotate,rotate?s.slot:slot]);if(chips.sig===sig)return;chips.sig=sig;box.replaceChildren();
 for(const c of list){const b=el("button","chip"+(!rotate&&slot===c.slot||rotate&&s.slot===c.slot?" on":""),c.name);b.title=c.title;b.onclick=()=>{slot=c.slot;rotate=0;queue();chips.sig="";render(Object.assign({},S,{slot}))};box.append(b)}
 const r=el("button","chip"+(rotate?" on":""),"Rotate");r.onclick=()=>{rotate=rotate?0:300;queue();chips.sig="";render(S)};box.append(r);
 $("rotrow").style.display=rotate?"flex":"none";$("rot").value=String(rotate||300)}
function slide(){for(const s of [$("seg"),$("kseg"),$("tseg")]){const bs=[...s.querySelectorAll("button")];s.style.setProperty("--i",Math.max(0,bs.findIndex(b=>b.classList.contains("on"))));if(!s.classList.contains("ready"))requestAnimationFrame(()=>requestAnimationFrame(()=>s.classList.add("ready")))}}
function send(h){fit.h=h;window.ipc.postMessage(JSON.stringify({id:0,path:'/ui/size',body:String(h)}))}
function fit(){let h=document.body.offsetHeight+2;for(const c of document.querySelectorAll(".col")){h+=(c.classList.contains("open")?c.firstElementChild.scrollHeight:0)-c.offsetHeight}
 h=Math.round(h);if(h===fit.t)return;fit.t=h;clearTimeout(fit.d);if(!fit.h||h>fit.h)send(h);else fit.d=setTimeout(()=>send(h),260)}
for(const b of $("kseg").querySelectorAll("button"))b.onclick=()=>{kind=b.dataset.k;render(S);queue()};
for(const b of $("seg").querySelectorAll("button"))b.onclick=()=>{mode=b.dataset.m;render(Object.assign({},S,{mode}));queue()};
$("f").addEventListener("input",queue);
$("rot").onchange=()=>{rotate=+$("rot").value;queue()};
for(const i of ["c","p","s","u","g"])$(i).addEventListener("change",queue);
const go=async p=>{render(await (await fetch(p,{method:"POST",body:"{}"})).json())};$("conn").onclick=()=>go("/api/connect");$("disc").onclick=()=>go("/api/disconnect");
$("quit").onclick=()=>window.ipc.postMessage(JSON.stringify({id:0,path:"/ui/hide",body:""}));
$("ql").onclick=async e=>{e.preventDefault();await fetch("/api/quit",{method:"POST",body:"{}"});$("st").textContent="The app was closed";$("dot").className="dot"};
async function poll(){if(timer)return;try{render(await (await fetch("/api/status")).json())}catch(e){$("st").textContent="The app was closed"}}

let tab="",ED={card:null,pair:null,v:false,slot:0,msg:""};
async function api(path,body){const r=await fetch(path,{method:"POST",body:JSON.stringify(body||{})});let j={};try{j=await r.json()}catch(e){}if(!r.ok)throw new Error(j.message||j.error||"Something went wrong");return j}
function showTab(t){tab=t;for(const b of $("tseg").querySelectorAll("button"))b.classList.toggle("on",b.dataset.t===t);for(const n of ["card","extras","set"])$("t-"+n).hidden=n!==t;slide();if(t!=="set")edLoad();fit()}
async function edLoad(){const box=$("t-"+tab);if(!S||!S.verified){box.replaceChildren(el("div","hint","Connect your kiss.red account above and your cards show up here."));return}
 if(!ED.card){box.replaceChildren(el("div","hint","Loading..."))}
 try{ED.card=(await api("/api/card/get")).card;ED.pair=(await api("/api/pair/get")).pair;ED.v=true;edDraw()}catch(e){box.replaceChildren(el("div","msg",e.message))}}
function cardsOf(){return ED.card.cards||[]}
function curRow(){return cardsOf().find(c=>c.slot===ED.slot)||{slot:ED.slot}}
function row0(){return cardsOf().find(c=>c.slot===0)||{slot:0}}
function body(c,over){return Object.assign({slot:c.slot,name:c.name||"",kind:c.kind||"listening",title:c.title||"",bio:c.bio||"",btn_label:c.btn_label||"",btn_url:c.btn_url||"",sched:c.sched||"",enabled:!!ED.card.enabled,show_views:!!ED.card.show_views,together_since:ED.card.together_since||"",together_label:ED.card.together_label||""},over||{})}
async function put(b,ok){try{ED.card=(await api("/api/card/save",b)).card;flag(ok||"Saved \u2713");return true}catch(e){flag(e.message,true);ED.msg=e.message;return false}}
function fld(label,node,cls){const w=el("div","fld"+(cls?" "+cls:""));if(label)w.append(el("div","lab",label));w.append(node);return w}
function inp(id,ph,max,val,type){const p=el("div","pre"),i=document.createElement("input");i.type=type||"text";i.id=id;if(max)i.maxLength=max;if(ph)i.placeholder=ph;i.value=val||"";p.append(i);return p}
function tog(text,on,fn){const l=el("label","tg"),sp=el("span",null,text),i=document.createElement("input");i.type="checkbox";i.checked=on;i.onchange=()=>fn(i.checked);l.append(sp,i,el("i","sw"));return l}
function btn(text,cls,fn){const b=el("button","mini "+cls,text);b.onclick=fn;return b}
function pic(which,c,saved){const w=el("div","pic"),u=which==="large"?c.large_url:c.small_url;
 if(u&&/^https:\/\/media\.kiss\.red\//.test(u)){const i=el("img");i.alt="";i.src=u;w.append(i)}else w.append(el("div","nopic","none"));
 const f=document.createElement("input");f.type="file";f.accept="image/png,image/jpeg,image/webp";f.hidden=true;
 f.onchange=()=>{const file=f.files[0];if(!file)return;if(file.size>1048576){flag("The image must be 1 MB or less",true);return}const rd=new FileReader();rd.onload=async()=>{try{flag("Uploading...");ED.card=(await api("/api/card/image",{slot:which,card:ED.slot,data:String(rd.result).split(",")[1]})).card;flag("Saved \u2713");edDraw()}catch(e){flag(e.message,true)}};rd.readAsDataURL(file)};
 const bt=el("div","bt");const pick=btn(u?"Change":"Choose","line",()=>f.click());if(!saved)pick.disabled=true,pick.title="Save the card first";bt.append(pick,f);
 if(u)bt.append(btn("Remove","red",async()=>{try{ED.card=(await api("/api/card/image-delete",{slot:which,card:ED.slot})).card;flag("Removed");edDraw()}catch(e){flag(e.message,true)}}));w.append(bt);return w}
function edDraw(){if(tab==="card")drawCard();else if(tab==="extras")drawExtras();fit()}
function drawCard(){const box=$("t-card"),c=curRow(),list=cardsOf(),saved=list.some(x=>x.slot===ED.slot);box.replaceChildren();
 box.append(tog("Show my card in Discord",!!ED.card.enabled,async on=>{ED.card.enabled=on;const ok=await put(body(row0(),{enabled:on}));if(!ok)ED.card.enabled=!on;edDraw()}));
 const chipsBox=el("div","chips");chipsBox.style.margin="6px 0 12px";
 for(const x of list){const b=el("button","chip"+(x.slot===ED.slot?" on":""),x.name||"Card "+(x.slot+1));b.onclick=()=>{ED.slot=x.slot;drawCard();fit()};chipsBox.append(b)}
 if(list.length<(ED.card.max_cards||5)){const used=new Set(list.map(x=>x.slot));let free=0;while(used.has(free))free++;const a=el("button","chip"+(!saved?" on":""),"+ Add");a.onclick=()=>{ED.slot=free;drawCard();fit()};chipsBox.append(a)}
 box.append(chipsBox);
 box.append(fld("NAME IN THE APP",inp("e-name","Night",20,c.name)));
 box.append(fld("TITLE (FIRST LINE)",inp("e-title","Your title",60,c.title)));
 const ta=document.createElement("textarea");ta.id="e-bio";ta.maxLength=170;ta.placeholder="Shown under the title";ta.value=c.bio||"";const pb=el("div","pre");pb.append(ta);const cn=el("div","cnt",(c.bio||"").length+"/170");ta.oninput=()=>{cn.textContent=ta.value.length+"/170"};const bw=fld("BIO",pb);bw.append(cn);box.append(bw);
 const two=el("div","fld two"),a=el("div"),b=el("div");a.append(el("div","lab","PHOTO"),pic("large",c,saved));b.append(el("div","lab","ICON"),pic("small",c,saved));two.append(a,b);box.append(two);
 const bt=el("div","fld two"),b1=el("div"),b2=el("div");b1.append(el("div","lab","SECOND BUTTON"),inp("e-bl","Label",32,c.btn_label));b2.append(el("div","lab","BUTTON LINK"),inp("e-bu","https://",256,c.btn_url));bt.append(b1,b2);box.append(bt);
 const m=/^(\d\d:\d\d)-(\d\d:\d\d)$/.exec(c.sched||""),tm=el("div","fld two"),t1=el("div"),t2=el("div");t1.append(el("div","lab","SHOW FROM (OPTIONAL)"),inp("e-from","",0,m?m[1]:"","time"));t2.append(el("div","lab","UNTIL"),inp("e-to","",0,m?m[2]:"","time"));tm.append(t1,t2);box.append(tm);
 const msg=el("div","msg");msg.id="e-msg";box.append(msg);
 const r2=el("div","row2");r2.append(btn("Save card","",async()=>{const f=$("e-from").value,t=$("e-to").value;const ok=await put(body(c,{slot:ED.slot,name:$("e-name").value,title:$("e-title").value,bio:$("e-bio").value,btn_label:$("e-bl").value,btn_url:$("e-bu").value,sched:f&&t?f+"-"+t:""}));if(ok)edDraw();else $("e-msg").textContent=ED.msg}),el("span","sp"));
 if(saved&&ED.slot>0)r2.append(btn("Delete card","red",async()=>{try{ED.card=(await api("/api/card/slot-delete",{slot:ED.slot})).card;ED.slot=0;flag("Deleted");edDraw()}catch(e){flag(e.message,true)}}));box.append(r2)}
function drawExtras(){const box=$("t-extras"),P=ED.pair||{status:"none"};box.replaceChildren();
 box.append(tog("Show how many people visited my profile",!!ED.card.show_views,async on=>{const ok=await put(body(row0(),{show_views:on}));if(!ok)ED.card.show_views=!on;edDraw()}));
 const tw=el("div","fld two"),a=el("div"),b=el("div");a.append(el("div","lab","TOGETHER SINCE"),inp("x-date","",0,ED.card.together_since||"","date"));b.append(el("div","lab","COUNTER TEXT"),inp("x-lab","together",20,ED.card.together_label||""));tw.append(a,b);tw.style.marginTop="12px";box.append(tw);
 box.append(el("div","hint","Shown as one short line, for example \u201c214 days together \u00b7 1,204 views\u201d."));
 const msg=el("div","msg");msg.id="x-msg";box.append(msg);
 const r1=el("div","row2");r1.append(btn("Save","",async()=>{const ok=await put(body(row0(),{together_since:$("x-date").value,together_label:$("x-lab").value}));if(ok)edDraw();else $("x-msg").textContent=ED.msg}));box.append(r1);
 const pb=el("div","pairbox");pb.style.marginTop="14px";pb.append(el("div","lab","COUPLE CARD"));
 const say=t=>pb.append(el("div","hint",t));
 const pairDo=async(path,b)=>{try{ED.pair=(await api(path,b)).pair;flag("Done \u2713");drawExtras();fit()}catch(e){flag(e.message,true);$("x-msg").textContent=e.message}};
 if(P.status==="active"){say("Paired with @"+P.handle+". Your card shows a button to their page.");pb.append(btn("End pairing","red",()=>pairDo("/api/pair/end")))}
 else if(P.status==="outgoing"){say("Request sent to @"+P.handle+". Waiting for them to accept.");pb.append(btn("Cancel request","red",()=>pairDo("/api/pair/end")))}
 else if(P.status==="incoming"){say("@"+P.handle+" wants to pair with you.");const r=el("div","row2");r.style.marginTop="6px";r.append(btn("Accept","",()=>pairDo("/api/pair/accept")),btn("Decline","red",()=>pairDo("/api/pair/end")));pb.append(r)}
 else{say("Pair with one other member. Both of you accept, and either can end it. Your card gets a button to their page.");pb.append(inp("x-who","their username",32,""));const r=el("div","row2");r.append(btn("Send request","",()=>pairDo("/api/pair/request",{handle:$("x-who").value})));pb.append(r)}
 box.append(pb)}
for(const b of $("tseg").querySelectorAll("button"))b.onclick=()=>showTab(b.dataset.t);
new ResizeObserver(fit).observe($("m0"));if(document.fonts&&document.fonts.ready)document.fonts.ready.then(fit);
poll().then(()=>showTab(S&&S.verified?"card":"set"));setInterval(poll,2000);
</script></body></html>
"##;

const MENU: &str = r##"<!DOCTYPE html>
<html lang="en"><head><meta charset="utf-8"><title>kiss.red menu</title>
<style>
*{box-sizing:border-box}html,body{margin:0;height:100%;overflow:hidden;background:#14141c;color:#ececf1;font:13px system-ui,Segoe UI,sans-serif;user-select:none}
body{padding:6px;border:1px solid #2d2d3b}
main{transform:translateY(8px);opacity:0;transition:transform .16s cubic-bezier(.2,.8,.2,1),opacity .12s ease}body.in main{transform:none;opacity:1}
button{display:flex;align-items:center;gap:10px;width:100%;height:40px;padding:0 10px;border:0;border-radius:8px;background:transparent;color:inherit;font:inherit;font-weight:600;text-align:left;cursor:pointer}
button:hover,button:focus{background:#23232f;outline:0}button.q:hover,button.q:focus{background:#3a2229;color:#ff9aa8}
img{border-radius:5px}
</style></head><body><main>
<button id="o"><img src="data:image/png;base64,{{ICON}}" width="18" height="18" alt="">Open kiss.red presence</button>
<button id="q" class="q"><span style="width:18px;text-align:center">&#x2715;</span>Quit</button>
</main><script>
const send=(path)=>window.ipc.postMessage(JSON.stringify({id:0,path,body:'{}'}));
document.getElementById('o').onclick=()=>send('/ui/open');
document.getElementById('q').onclick=()=>{send('/api/quit');send('/ui/hide-menu')};
document.addEventListener('keydown',e=>{if(e.key==='Escape')send('/ui/hide-menu')});
addEventListener('load',()=>{requestAnimationFrame(()=>document.body.classList.add('in'));document.getElementById('o').focus()});
</script></body></html>
"##;
