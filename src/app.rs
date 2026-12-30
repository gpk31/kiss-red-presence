use crate::web::{self, Shared};
use serde_json::Value;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tao::dpi::{PhysicalPosition, PhysicalSize};
use tao::event::{Event, StartCause, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder};
use tao::window::{Icon as WinIcon, Window, WindowBuilder};
use tray_icon::menu::{Menu, MenuEvent, MenuItem};
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use wry::{WebView, WebViewBuilder};

const ICON_RGBA: &[u8] = include_bytes!("../assets/icon-64.rgba");

pub enum Ui {
    Open,
    Hide,
    Size(f64),
    HideMenu,
    Reply(u64, u16, String),
}

pub type Proxy = tao::event_loop::EventLoopProxy<Ui>;

pub struct App {
    pub event_loop: tao::event_loop::EventLoop<Ui>,
}

pub fn new_loop() -> App {
    #[allow(unused_mut)]
    let mut event_loop = EventLoopBuilder::<Ui>::with_user_event().build();
    #[cfg(target_os = "macos")]
    {
        use tao::platform::macos::{ActivationPolicy, EventLoopExtMacOS};
        event_loop.set_activation_policy(ActivationPolicy::Accessory);
    }
    App { event_loop }
}

fn build_view(window: &Window, proxy: Proxy, html: String) -> Result<WebView, String> {
    let ipc_proxy = proxy;
    let shared_for_ipc = SHARED.get().cloned().ok_or("no state")?;
    #[cfg(target_os = "windows")]
    let ctx: &'static mut wry::WebContext = {
        static CTX: std::sync::atomic::AtomicPtr<wry::WebContext> = std::sync::atomic::AtomicPtr::new(std::ptr::null_mut());
        let mut p = CTX.load(std::sync::atomic::Ordering::SeqCst);
        if p.is_null() {
            let dir = std::env::var_os("LOCALAPPDATA")
                .map(std::path::PathBuf::from)
                .unwrap_or_else(std::env::temp_dir)
                .join("kiss-red-presence")
                .join("webview");
            let _ = std::fs::create_dir_all(&dir);
            p = Box::into_raw(Box::new(wry::WebContext::new(Some(dir))));
            CTX.store(p, std::sync::atomic::Ordering::SeqCst);
        }
        unsafe { &mut *p }
    };
    #[cfg(target_os = "windows")]
    let builder = WebViewBuilder::new_with_web_context(ctx);
    #[cfg(not(target_os = "windows"))]
    let builder = WebViewBuilder::new();
    let builder = builder
        .with_html(html)
        .with_background_color((15, 15, 22, 255))
        .with_ipc_handler(move |req| {
            let Ok(v) = serde_json::from_str::<Value>(req.body()) else { return };
            let id = v.get("id").and_then(Value::as_u64).unwrap_or(0);
            let path = v.get("path").and_then(Value::as_str).unwrap_or("");
            let body = v.get("body").and_then(Value::as_str).unwrap_or("");
            match path {
                "/ui/hide" => {
                    let _ = ipc_proxy.send_event(Ui::Hide);
                    return;
                }
                "/ui/hide-menu" => {
                    let _ = ipc_proxy.send_event(Ui::HideMenu);
                    return;
                }
                "/ui/open" => {
                    let _ = ipc_proxy.send_event(Ui::HideMenu);
                    let _ = ipc_proxy.send_event(Ui::Open);
                    return;
                }
                "/ui/size" => {
                    if let Ok(h) = body.trim().parse::<f64>() {
                        let _ = ipc_proxy.send_event(Ui::Size(h));
                    }
                    return;
                }
                _ => {}
            }
            if crate::remote::is_remote(path) {
                let shared = shared_for_ipc.clone();
                let proxy = ipc_proxy.clone();
                let path = path.to_string();
                let body = body.to_string();
                std::thread::spawn(move || {
                    let (code, text) = crate::remote::call(&shared, &path, &body);
                    let _ = proxy.send_event(Ui::Reply(id, code, text));
                });
                return;
            }
            let (code, text) = web::handle(&shared_for_ipc, path, body);
            let _ = ipc_proxy.send_event(Ui::Reply(id, code, text));
        })
        .with_navigation_handler(|url| {
            if url.starts_with("http://") || url.starts_with("https://") {
                crate::sys::open_url(&url);
                false
            } else {
                true
            }
        })
        .with_new_window_req_handler(|url, _| {
            crate::sys::open_url(&url);
            wry::NewWindowResponse::Deny
        });
    #[cfg(target_os = "linux")]
    let view = {
        use tao::platform::unix::WindowExtUnix;
        use wry::WebViewBuilderExtUnix;
        builder.build_gtk(window.default_vbox().ok_or("no window box")?)
    };
    #[cfg(not(target_os = "linux"))]
    let view = builder.build(window);
    view.map_err(|e| e.to_string())
}

static SHARED: std::sync::OnceLock<Arc<Mutex<Shared>>> = std::sync::OnceLock::new();

const PANEL_W: f64 = 340.0;
const PANEL_H: f64 = 480.0;
const MENU_W: f64 = 214.0;
const MENU_H: f64 = 96.0;

fn place(window: &Window, target: &tao::event_loop::EventLoopWindowTarget<Ui>, icon: Option<(f64, f64, f64, f64)>, win_w: f64, win_h: f64, gap_px: f64) {
    let monitors: Vec<_> = target.available_monitors().collect();
    let primary = target.primary_monitor().or_else(|| monitors.first().cloned());
    let pick = icon
        .and_then(|(x, y, w, h)| {
            let (cx, cy) = (x + w / 2.0, y + h / 2.0);
            monitors.iter().find(|m| {
                let (mx, my) = (m.position().x as f64, m.position().y as f64);
                let (mw, mh) = (m.size().width as f64, m.size().height as f64);
                cx >= mx && cx < mx + mw && cy >= my && cy < my + mh
            })
        })
        .cloned()
        .or(primary);
    let Some(m) = pick else { return };
    let scale = m.scale_factor();
    let (mx, my) = (m.position().x as f64, m.position().y as f64);
    let (mw, mh) = (m.size().width as f64, m.size().height as f64);
    let (pw, ph, gap) = (win_w * scale, (win_h * scale).min(mh - 24.0 * scale), gap_px * scale);
    let (x, y) = match icon {
        Some((ix, iy, iw, ih)) => {
            let (cx, cy) = (ix + iw / 2.0, iy + ih / 2.0);
            let edges = [(cy - my, 0), (my + mh - cy, 1), (cx - mx, 2), (mx + mw - cx, 3)];
            let nearest = edges.iter().min_by(|a, b| a.0.partial_cmp(&b.0).unwrap()).map(|e| e.1).unwrap_or(1);
            match nearest {
                0 => (cx - pw / 2.0, iy + ih + gap),
                1 => (cx - pw / 2.0, iy - ph - gap),
                2 => (ix + iw + gap, cy - ph / 2.0),
                _ => (ix - pw - gap, cy - ph / 2.0),
            }
        }
        None => {
            #[cfg(target_os = "windows")]
            {
                (mx + mw - pw - gap, my + mh - ph - 56.0 * scale)
            }
            #[cfg(not(target_os = "windows"))]
            {
                (mx + mw - pw - gap, my + 36.0 * scale)
            }
        }
    };
    let x = x.max(mx + gap).min(mx + mw - pw - gap);
    let y = y.max(my + gap).min(my + mh - ph - gap);
    window.set_inner_size(PhysicalSize::new(pw.round() as u32, ph.round() as u32));
    window.set_outer_position(PhysicalPosition::new(x.round() as i32, y.round() as i32));
}

fn icon_box(tray: &Option<tray_icon::TrayIcon>) -> Option<(f64, f64, f64, f64)> {
    let r = tray.as_ref()?.rect()?;
    Some((r.position.x, r.position.y, r.size.width as f64, r.size.height as f64))
}

pub fn run(app: App, shared: Arc<Mutex<Shared>>, open_now: bool, selftest: bool) -> ! {
    let _ = SHARED.set(shared.clone());
    let open_item = MenuItem::new("Open kiss.red presence", true, None);
    let quit_item = MenuItem::new("Quit", true, None);
    let menu = Menu::new();
    let _ = menu.append_items(&[&open_item, &quit_item]);
    let (open_id, quit_id) = (open_item.id().clone(), quit_item.id().clone());
    let mut tray: Option<tray_icon::TrayIcon> = None;
    let mut win: Option<(Window, WebView)> = None;
    let mut shown = false;
    let mut lost_focus_at: Option<Instant> = None;
    let mut opened_at: Option<Instant> = None;
    let mut check_at: Option<Instant> = None;
    let mut refocus_tries = 0u32;
    let selftest_start = Instant::now();
    let mut first = open_now;
    let mut panel_h = PANEL_H;
    let mut last_icon: Option<(f64, f64, f64, f64)> = None;
    let mut menu_win: Option<(Window, WebView)> = None;
    let mut menu_shown = false;
    let mut menu_check_at: Option<Instant> = None;
    let mut menu_opened_at: Option<Instant> = None;
    let mut menu_tries = 0u32;
    let mut menu_closed_at: Option<Instant> = None;
    let mut win_idle: Option<Instant> = None;
    let mut st_hidden = false;
    let mut st_reopened = false;
    let mut st_first_ok = false;
    let mut menu_idle: Option<Instant> = None;
    let loop_proxy = app.event_loop.create_proxy();

    app.event_loop.run(move |event, target, flow| {
        let wait = if check_at.is_some() { 80 } else { 250 };
        *flow = ControlFlow::WaitUntil(Instant::now() + Duration::from_millis(wait));
        let mut want_open: Option<Option<(f64, f64, f64, f64)>> = None;
        let mut want_hide = false;
        let mut why = "";
        match event {
            Event::NewEvents(StartCause::Init) => {
                let icon = Icon::from_rgba(ICON_RGBA.to_vec(), 64, 64).ok();
                let mut b = TrayIconBuilder::new().with_tooltip("kiss.red presence");
                #[cfg(not(windows))]
                {
                    b = b.with_menu(Box::new(menu.clone()));
                }
                #[cfg(target_os = "macos")]
                {
                    b = b.with_menu_on_left_click(false);
                }
                if let Some(i) = icon {
                    b = b.with_icon(i);
                }
                match b.build() {
                    Ok(t) => tray = Some(t),
                    Err(e) => crate::sys::alert(&format!("Could not put the icon next to the clock: {e}")),
                }
                if first {
                    first = false;
                    want_open = Some(icon_box(&tray));
                    why = "first run";
                }
            }
            Event::UserEvent(Ui::Open) => {
                crate::apply_pending(&shared);
                want_open = Some(icon_box(&tray));
                why = "second launch";
            }
            Event::UserEvent(Ui::Hide) => {
                want_hide = true;
                why = "escape";
            }
            Event::UserEvent(Ui::Reply(id, code, text)) => {
                if let Some((_, view)) = &win {
                    let lit = serde_json::to_string(&text).unwrap_or_else(|_| "\"{}\"".into());
                    let _ = view.evaluate_script(&format!("window.__r({id},{code},{lit})"));
                }
            }
            Event::UserEvent(Ui::Size(h)) => {
                let h = h.max(220.0).min(760.0);
                if (h - panel_h).abs() > 1.0 {
                    panel_h = h;
                    if let (true, Some((w, _))) = (shown, &win) {
                        place(w, target, last_icon, PANEL_W, panel_h, 10.0);
                    }
                }
            }
            Event::UserEvent(Ui::HideMenu) => {
                if let Some((w, _)) = &menu_win {
                    w.set_visible(false);
                }
                if menu_shown {
                    menu_closed_at = Some(Instant::now());
                    crate::sys::log("menu closed");
                }
                menu_shown = false;
                menu_check_at = None;
            }
            Event::WindowEvent { window_id, event: WindowEvent::Focused(false), .. } => {
                if menu_win.as_ref().map(|(w, _)| w.id() == window_id).unwrap_or(false) {
                    if menu_shown && menu_check_at.is_none() {
                        menu_check_at = Some(Instant::now() + Duration::from_millis(160));
                    }
                } else if shown && check_at.is_none() {
                    check_at = Some(Instant::now() + Duration::from_millis(220));
                }
            }
            Event::WindowEvent { window_id, event: WindowEvent::Focused(true), .. } => {
                if menu_win.as_ref().map(|(w, _)| w.id() == window_id).unwrap_or(false) {
                    menu_check_at = None;
                } else {
                    check_at = None;
                }
            }
            Event::WindowEvent { event: WindowEvent::CloseRequested, .. } => {
                want_hide = true;
                why = "close request";
            }
            _ => {}
        }
        while let Ok(ev) = MenuEvent::receiver().try_recv() {
            if ev.id == open_id {
                want_open = Some(icon_box(&tray));
                why = "menu";
            } else if ev.id == quit_id {
                shared.lock().unwrap().quit = true;
            }
        }
        let mut want_menu: Option<(f64, f64, f64, f64)> = None;
        while let Ok(ev) = TrayIconEvent::receiver().try_recv() {
            if let TrayIconEvent::Click { button: MouseButton::Right, button_state: MouseButtonState::Up, rect, .. } = &ev {
                let boxed = (rect.position.x, rect.position.y, rect.size.width as f64, rect.size.height as f64);
                let just_closed = menu_closed_at.map(|t| t.elapsed() < Duration::from_millis(350)).unwrap_or(false);
                if menu_shown {
                    want_hide_menu_now(&mut menu_win, &mut menu_shown, &mut menu_closed_at);
                } else if !just_closed {
                    want_menu = Some(boxed);
                }
            }
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, rect, .. } = ev {
                let boxed = Some((rect.position.x, rect.position.y, rect.size.width as f64, rect.size.height as f64));
                last_icon = boxed;
                let just_closed = lost_focus_at.map(|t| t.elapsed() < Duration::from_millis(350)).unwrap_or(false);
                if shown {
                    want_hide = true;
                    why = "icon click";
                } else if !just_closed {
                    want_open = Some(boxed);
                    why = "icon click";
                }
            }
        }
        if let Some(t) = check_at {
            if Instant::now() >= t {
                check_at = None;
                if let (true, Some((w, _))) = (shown, &win) {
                    let age = opened_at.map(|o| o.elapsed()).unwrap_or_default();
                    if w.is_focused() {
                    } else if age < Duration::from_millis(1500) && refocus_tries < 4 {
                        refocus_tries += 1;
                        w.set_focus();
                        check_at = Some(Instant::now() + Duration::from_millis(250));
                        crate::sys::log(&format!("panel lost focus {}ms after opening, taking it back ({})", age.as_millis(), refocus_tries));
                    } else {
                        want_hide = true;
                        why = "clicked elsewhere";
                        lost_focus_at = Some(Instant::now());
                    }
                }
            }
        }
        if let Some(t) = menu_check_at {
            if Instant::now() >= t {
                menu_check_at = None;
                if let (true, Some((w, _))) = (menu_shown, &menu_win) {
                    let age = menu_opened_at.map(|o| o.elapsed()).unwrap_or_default();
                    if w.is_focused() {
                    } else if age < Duration::from_millis(900) && menu_tries < 3 {
                        menu_tries += 1;
                        w.set_focus();
                        menu_check_at = Some(Instant::now() + Duration::from_millis(200));
                    } else {
                        want_hide_menu_now(&mut menu_win, &mut menu_shown, &mut menu_closed_at);
                        crate::sys::log("menu closed: clicked elsewhere");
                    }
                }
            }
        }
        if let Some(at) = want_menu {
            if shown {
                if let Some((w, _)) = &win {
                    w.set_visible(false);
                }
                shown = false;
                check_at = None;
                crate::sys::log("panel closed: right click");
            }
            last_icon = Some(at);
            if menu_win.is_none() {
                menu_win = make_window(target, "kiss.red menu").and_then(|w| build_view(&w, loop_proxy.clone(), web::menu_html()).ok().map(|v| (w, v)));
                if menu_win.is_none() {
                    crate::sys::log("menu window failed, opening the panel instead");
                    shared.lock().unwrap().menu_failed = true;
                }
            }
            if let Some((w, v)) = &menu_win {
                place(w, target, Some(at), MENU_W, MENU_H, 6.0);
                w.set_visible(true);
                w.set_focus();
                menu_opened_at = Some(Instant::now());
                menu_tries = 0;
                menu_check_at = None;
                menu_shown = true;
                crate::sys::log("menu opened");
                let _ = v.evaluate_script("document.body.classList.remove('in');requestAnimationFrame(()=>requestAnimationFrame(()=>document.body.classList.add('in')))");
            } else {
                want_open = Some(Some(at));
                why = "right click";
            }
        }
        if want_hide {
            if let Some((w, _)) = &win {
                w.set_visible(false);
            }
            if shown {
                crate::sys::log(&format!("panel closed: {why}"));
            }
            shown = false;
            check_at = None;
        }
        if selftest {
            let t = selftest_start.elapsed();
            if t > Duration::from_secs(7) && !st_hidden {
                st_hidden = true;
                st_first_ok = shown && win.as_ref().map(|(w, _)| w.is_visible()).unwrap_or(false);
                crate::sys::log(&format!("selftest: panel visible after 7s = {st_first_ok}"));
                if let Some((w, _)) = &win {
                    w.set_visible(false);
                }
                shown = false;
            }
            if t > Duration::from_secs(14) && !st_reopened {
                st_reopened = true;
                crate::sys::log(&format!("selftest: panel released = {}", win.is_none()));
                want_open = Some(None);
                why = "selftest";
            }
            if t > Duration::from_secs(17) {
                let visible = shown && win.as_ref().map(|(w, _)| w.is_visible()).unwrap_or(false);
                crate::sys::log(&format!("selftest: panel visible after reopen = {visible}"));
                std::process::exit(if visible && st_first_ok { 0 } else { 1 });
            }
        }
        if let Some(at) = want_open {
            if win.is_none() {
                match make_window(target, "kiss.red presence") {
                    Some(w) => match build_view(&w, loop_proxy.clone(), web::page_html()) {
                        Ok(v) => win = Some((w, v)),
                        Err(e) => crate::sys::alert(&format!("Could not open the panel: {e}. On Windows this needs the Microsoft Edge WebView2 Runtime (https://go.microsoft.com/fwlink/p/?LinkId=2124703).")),
                    },
                    None => {}
                }
            }
            if let Some((w, v)) = &win {
                last_icon = at;
                place(w, target, at, PANEL_W, panel_h, 10.0);
                w.set_visible(true);
                w.set_focus();
                opened_at = Some(Instant::now());
                refocus_tries = 0;
                check_at = None;
                crate::sys::log(&format!("panel opened: {why}"));
                let _ = v.evaluate_script("document.body.classList.remove('in');requestAnimationFrame(()=>requestAnimationFrame(()=>document.body.classList.add('in')))");
                shown = true;
            }
        }
        if shared.lock().unwrap().quit {
            tray = None;
            win = None;
        }
        if shown { win_idle = None } else if win.is_some() {
            if win_idle.get_or_insert_with(Instant::now).elapsed() > Duration::from_millis(1500) {
                win = None;
                win_idle = None;
                crate::sys::log("panel released");
            }
        }
        if menu_shown { menu_idle = None } else if menu_win.is_some() {
            if menu_idle.get_or_insert_with(Instant::now).elapsed() > Duration::from_millis(1500) {
                menu_win = None;
                menu_idle = None;
            }
        }
        let _ = &tray;
    })
}

fn make_window(target: &tao::event_loop::EventLoopWindowTarget<Ui>, title: &str) -> Option<Window> {
    let icon = WinIcon::from_rgba(ICON_RGBA.to_vec(), 64, 64).ok();
    let builder = WindowBuilder::new()
        .with_title(title)
        .with_decorations(false)
        .with_resizable(false)
        .with_always_on_top(true)
        .with_visible(false)
        .with_window_icon(icon);
    #[cfg(target_os = "windows")]
    let builder = {
        use tao::platform::windows::WindowBuilderExtWindows;
        builder.with_skip_taskbar(true).with_undecorated_shadow(true)
    };
    #[cfg(target_os = "linux")]
    let builder = {
        use tao::platform::unix::WindowBuilderExtUnix;
        builder.with_skip_taskbar(true)
    };
    match builder.build(target) {
        Ok(w) => Some(w),
        Err(e) => {
            crate::sys::alert(&format!("Could not open a window: {e}"));
            None
        }
    }
}

fn want_hide_menu_now(menu_win: &mut Option<(Window, WebView)>, shown: &mut bool, closed_at: &mut Option<Instant>) {
    if let Some((w, _)) = menu_win {
        w.set_visible(false);
    }
    if *shown {
        *closed_at = Some(Instant::now());
    }
    *shown = false;
}
