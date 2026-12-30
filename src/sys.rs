use serde_json::{Map, Value};
use std::io::{BufRead, BufReader};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use crate::logic::{parse_media_line, Track};

#[cfg(windows)]
fn hide(cmd: &mut Command) -> &mut Command {
    use std::os::windows::process::CommandExt;
    cmd.creation_flags(0x0800_0000)
}
#[cfg(not(windows))]
fn hide(cmd: &mut Command) -> &mut Command {
    cmd
}


pub fn config_path() -> PathBuf {
    let base = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from))
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("kiss-red-presence").join("config.json")
}

#[cfg(windows)]
fn system32(name: &str) -> PathBuf {
    let root = std::env::var_os("SystemRoot").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("C:\\Windows"));
    root.join("System32").join(name)
}

fn curl_path() -> PathBuf {
    #[cfg(windows)]
    {
        system32("curl.exe")
    }
    #[cfg(not(windows))]
    {
        PathBuf::from("curl")
    }
}

fn cq(v: &str) -> String {
    let mut o = String::from("\"");
    for c in v.chars() {
        match c {
            '\\' => o.push_str("\\\\"),
            '"' => o.push_str("\\\""),
            '\n' => o.push_str("\\n"),
            '\r' => o.push_str("\\r"),
            '\t' => o.push_str("\\t"),
            _ => o.push(c),
        }
    }
    o.push('"');
    o
}

fn curl_cfg(bearer: Option<&str>, body: Option<&str>) -> String {
    let mut c = String::new();
    if let Some(t) = bearer {
        c.push_str(&format!("header = {}\n", cq(&format!("Authorization: Bearer {t}"))));
    }
    if let Some(b) = body {
        c.push_str(&format!("header = \"Content-Type: application/json\"\ndata = {}\n", cq(b)));
    }
    c
}

pub fn load_config() -> Map<String, Value> {
    std::fs::read_to_string(config_path()).ok().and_then(|s| serde_json::from_str::<Value>(&s).ok()).and_then(|v| v.as_object().cloned()).unwrap_or_default()
}

pub fn save_config(cfg: &Map<String, Value>) -> std::io::Result<()> {
    let p = config_path();
    if let Some(dir) = p.parent() {
        std::fs::create_dir_all(dir)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700));
        }
    }
    let text = serde_json::to_string_pretty(&Value::Object(cfg.clone())).unwrap_or_default();
    #[cfg(unix)]
    {
        use std::io::Write;
        use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
        let tmp = p.with_extension("tmp");
        let mut f = std::fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(&tmp)?;
        f.write_all(text.as_bytes())?;
        drop(f);
        let _ = std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600));
        return std::fs::rename(tmp, p);
    }
    #[cfg(not(unix))]
    std::fs::write(p, text)
}


pub fn http_download(url: &str, path: &std::path::Path, max: u64) -> bool {
    if !url.starts_with("https://kiss.red/") {
        return false;
    }
    let mut cmd = Command::new(curl_path());
    cmd.args(["-s", "-f", "-m", "120", "--proto", "=https", "--max-filesize", &max.to_string(), "-A", "kiss-red-presence", "-o"]).arg(path).args(["--", url]).stdout(Stdio::null()).stderr(Stdio::null()).stdin(Stdio::null());
    hide(&mut cmd).status().map(|s| s.success()).unwrap_or(false)
}

pub fn reports_version(exe: &std::path::Path, version: &str) -> bool {
    let mut cmd = Command::new(exe);
    cmd.arg("--version").stdout(Stdio::piped()).stderr(Stdio::null()).stdin(Stdio::null());
    match hide(&mut cmd).output() {
        Ok(o) => String::from_utf8_lossy(&o.stdout).trim() == format!("kiss-red-presence {version}"),
        Err(_) => false,
    }
}

pub fn spawn_updated(exe: &std::path::Path) -> bool {
    let mut cmd = Command::new(exe);
    cmd.args(["--after-update", "--background"]);
    cmd.stdout(Stdio::null()).stderr(Stdio::null()).stdin(Stdio::null());
    hide(&mut cmd).spawn().is_ok()
}

pub fn http_post(url: &str, bearer: Option<&str>, body: &str, timeout_secs: u32) -> Option<(u16, String)> {
    use std::io::Write;
    if !url.starts_with("https://kiss.red/") && !url.starts_with("https://api.kiss.red/") {
        return None;
    }
    let mut cmd = Command::new(curl_path());
    cmd.args(["-s", "-m", &timeout_secs.to_string(), "--proto", "=https", "-A", "kiss-red-presence", "-w", "\n%{http_code}", "-X", "POST", "-K", "-", "--", url]).stdout(Stdio::piped()).stderr(Stdio::null()).stdin(Stdio::piped());
    let mut child = hide(&mut cmd).spawn().ok()?;
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(curl_cfg(bearer, Some(body)).as_bytes());
    }
    let out = child.wait_with_output().ok()?;
    let text = String::from_utf8_lossy(&out.stdout).to_string();
    let (body, code) = text.rsplit_once('\n')?;
    let status: u16 = code.trim().parse().ok()?;
    if status == 0 {
        return None;
    }
    Some((status, body.to_string()))
}

pub fn http_call(method: &str, url: &str, bearer: &str, body: Option<&str>, timeout_secs: u32) -> Option<(u16, String)> {
    use std::io::Write;
    if !url.starts_with("https://api.kiss.red/v1/studio/") || !matches!(method, "GET" | "PUT" | "POST" | "DELETE") {
        return None;
    }
    let mut cmd = Command::new(curl_path());
    cmd.args(["-s", "-m", &timeout_secs.to_string(), "--proto", "=https", "-A", "kiss-red-presence", "-w", "\n%{http_code}", "-X", method, "-K", "-"]);
    cmd.args(["--", url]).stdout(Stdio::piped()).stderr(Stdio::null()).stdin(Stdio::piped());
    let mut child = hide(&mut cmd).spawn().ok()?;
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(curl_cfg(Some(bearer), body).as_bytes());
    }
    let out = child.wait_with_output().ok()?;
    let text = String::from_utf8_lossy(&out.stdout).to_string();
    let (body, code) = text.rsplit_once('\n')?;
    let status: u16 = code.trim().parse().ok()?;
    if status == 0 {
        return None;
    }
    Some((status, body.to_string()))
}

pub fn http_upload(url: &str, bearer: &str, fields: &[(&str, &str)], file: &std::path::Path, mime: &str) -> Option<(u16, String)> {
    use std::io::Write;
    if !url.starts_with("https://api.kiss.red/v1/studio/") {
        return None;
    }
    let mut cmd = Command::new(curl_path());
    cmd.args(["-s", "-m", "60", "--proto", "=https", "-A", "kiss-red-presence", "-w", "\n%{http_code}", "-K", "-"]);
    for (k, v) in fields {
        cmd.arg("--form-string").arg(format!("{k}={v}"));
    }
    cmd.arg("-F").arg(format!("file=@\"{}\";type={mime}", file.display()));
    cmd.args(["--", url]).stdout(Stdio::piped()).stderr(Stdio::null()).stdin(Stdio::piped());
    let mut child = hide(&mut cmd).spawn().ok()?;
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(curl_cfg(Some(bearer), None).as_bytes());
    }
    let out = child.wait_with_output().ok()?;
    let text = String::from_utf8_lossy(&out.stdout).to_string();
    let (body, code) = text.rsplit_once('\n')?;
    let status: u16 = code.trim().parse().ok()?;
    if status == 0 {
        return None;
    }
    Some((status, body.to_string()))
}

pub fn http_get_auth(url: &str, bearer: &str, timeout_secs: u32) -> Option<(u16, String)> {
    use std::io::Write;
    if !url.starts_with("https://api.kiss.red/") {
        return None;
    }
    let mut cmd = Command::new(curl_path());
    cmd.args(["-s", "-m", &timeout_secs.to_string(), "--proto", "=https", "-A", "kiss-red-presence", "-w", "\n%{http_code}", "-K", "-", "--", url]).stdout(Stdio::piped()).stderr(Stdio::null()).stdin(Stdio::piped());
    let mut child = hide(&mut cmd).spawn().ok()?;
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(curl_cfg(Some(bearer), None).as_bytes());
    }
    let out = child.wait_with_output().ok()?;
    let text = String::from_utf8_lossy(&out.stdout).to_string();
    let (body, code) = text.rsplit_once('\n')?;
    let status: u16 = code.trim().parse().ok()?;
    if status == 0 {
        return None;
    }
    Some((status, body.to_string()))
}

pub fn ping_card_day(token: &str) {
    if token.len() == 64 && token.bytes().all(|b| b.is_ascii_hexdigit()) {
        let _ = http_post("https://api.kiss.red/v1/public/presence-ping", Some(token), "{}", 20);
    }
}

pub fn http_get(url: &str, timeout_secs: u32) -> Option<(u16, String)> {
    if !url.starts_with("https://") {
        return None;
    }
    let mut cmd = Command::new(curl_path());
    cmd.args(["-s", "-m", &timeout_secs.to_string(), "-A", "kiss-red-presence", "-w", "\n%{http_code}", "--", url]).stdout(Stdio::piped()).stderr(Stdio::null()).stdin(Stdio::null());
    let out = hide(&mut cmd).output().ok()?;
    let text = String::from_utf8_lossy(&out.stdout).to_string();
    let (body, code) = text.rsplit_once('\n')?;
    let status: u16 = code.trim().parse().ok()?;
    if status == 0 {
        return None;
    }
    Some((status, body.to_string()))
}


#[cfg(windows)]
const PS_SCRIPT: &str = r#"
$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [System.Text.Encoding]::UTF8
Add-Type -AssemblyName System.Runtime.WindowsRuntime
$null = [Windows.Media.Control.GlobalSystemMediaTransportControlsSessionManager, Windows.Media.Control, ContentType = WindowsRuntime]
$asTask = ([System.WindowsRuntimeSystemExtensions].GetMethods() | Where-Object { $_.Name -eq 'AsTask' -and $_.GetParameters().Count -eq 1 -and $_.GetParameters()[0].ParameterType.Name -eq 'IAsyncOperation`1' })[0]
function Await($op, $type) { $t = $asTask.MakeGenericMethod($type).Invoke($null, @($op)); $t.Wait(-1) | Out-Null; $t.Result }
$mgrType = [Windows.Media.Control.GlobalSystemMediaTransportControlsSessionManager]
$propType = [Windows.Media.Control.GlobalSystemMediaTransportControlsSessionMediaProperties]
$mgr = Await ($mgrType::RequestAsync()) $mgrType
while ($true) {
  $out = @{}
  try {
    $chosen = $null
    foreach ($s in $mgr.GetSessions()) { if ([int]$s.GetPlaybackInfo().PlaybackStatus -eq 4) { $chosen = $s; break } }
    if (-not $chosen) { $chosen = $mgr.GetCurrentSession() }
    if ($chosen) {
      $p = Await ($chosen.TryGetMediaPropertiesAsync()) $propType
      $tl = $chosen.GetTimelineProperties()
      $status = [int]$chosen.GetPlaybackInfo().PlaybackStatus
      $dur = [math]::Max(0, $tl.EndTime.TotalSeconds - $tl.StartTime.TotalSeconds)
      $pos = $tl.Position.TotalSeconds
      if ($status -eq 4) {
        $age = ([DateTimeOffset]::UtcNow - $tl.LastUpdatedTime).TotalSeconds
        if ($age -gt 0 -and $age -lt 21600) { $pos += $age }
      }
      if ($dur -gt 0) { $pos = [math]::Min($pos, $dur) }
      $out = @{ app = $chosen.SourceAppUserModelId; title = $p.Title; artist = $p.Artist; album = $p.AlbumTitle; status = $status; pos = [math]::Round($pos, 1); dur = [math]::Round($dur, 1) }
    }
  } catch { $out = @{ error = $_.Exception.Message } }
  [Console]::Out.WriteLine(($out | ConvertTo-Json -Compress))
  [Console]::Out.Flush()
  Start-Sleep -Seconds 2
}
"#;

#[cfg(windows)]
fn encode_ps(s: &str) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let bytes: Vec<u8> = s.encode_utf16().flat_map(|c| c.to_le_bytes()).collect();
    let mut out = String::new();
    for ch in bytes.chunks(3) {
        let n = (ch[0] as u32) << 16 | (*ch.get(1).unwrap_or(&0) as u32) << 8 | *ch.get(2).unwrap_or(&0) as u32;
        out.push(T[(n >> 18 & 63) as usize] as char);
        out.push(T[(n >> 12 & 63) as usize] as char);
        out.push(if ch.len() > 1 { T[(n >> 6 & 63) as usize] as char } else { '=' });
        out.push(if ch.len() > 2 { T[(n & 63) as usize] as char } else { '=' });
    }
    out
}

pub fn start_media_watcher(latest: Arc<Mutex<Option<Track>>>) {
    #[cfg(windows)]
    thread::spawn(move || loop {
        let mut cmd = Command::new(system32("WindowsPowerShell\\v1.0\\powershell.exe"));
        cmd.args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-WindowStyle", "Hidden", "-EncodedCommand", &encode_ps(PS_SCRIPT)]).stdout(Stdio::piped()).stderr(Stdio::null()).stdin(Stdio::null());
        if let Ok(mut child) = hide(&mut cmd).spawn() {
            if let Some(out) = child.stdout.take() {
                for line in BufReader::new(out).lines().map_while(Result::ok) {
                    if let Some(t) = parse_media_line(&line) {
                        *latest.lock().unwrap() = Some(t);
                    }
                }
            }
            let _ = child.wait();
        }
        thread::sleep(Duration::from_secs(5));
    });
    #[cfg(not(windows))]
    thread::spawn(move || loop {
        let t = unix_track();
        *latest.lock().unwrap() = Some(t.unwrap_or_default());
        thread::sleep(Duration::from_secs(2));
    });
}

#[cfg(not(windows))]
fn unix_track() -> Option<Track> {
    #[cfg(target_os = "macos")]
    {
        const SCRIPT: &str = r#"
set out to ""
repeat with appName in {"Spotify", "Music"}
  if application appName is running then
    try
      tell application appName
        if player state is playing then
          set t to current track
          set d to duration of t
          if appName is "Spotify" then set d to d / 1000
          set out to (appName as text) & tab & (name of t) & tab & (artist of t) & tab & (album of t) & tab & (player position as text) & tab & (d as text)
          exit repeat
        end if
      end tell
    end try
  end if
end repeat
return out"#;
        let out = Command::new("osascript").args(["-e", SCRIPT]).stdin(Stdio::null()).stderr(Stdio::null()).output().ok()?;
        return crate::logic::parse_tab_line(String::from_utf8_lossy(&out.stdout).trim_end(), true, 1.0);
    }
    #[cfg(not(target_os = "macos"))]
    {
        let fmt = "{{status}}\t{{playerName}}\t{{title}}\t{{artist}}\t{{album}}\t{{position}}\t{{mpris:length}}";
        let out = Command::new("playerctl").args(["metadata", "--format", fmt]).stdin(Stdio::null()).stderr(Stdio::null()).output().ok()?;
        let line = String::from_utf8_lossy(&out.stdout).trim_end().to_string();
        return crate::logic::parse_tab_line(&line, false, 1_000_000.0);
    }
}


pub fn is_packaged() -> bool {
    #[cfg(windows)]
    {
        let mut len: u32 = 0;
        return unsafe { windows_sys::Win32::Storage::Packaging::Appx::GetCurrentPackageFullName(&mut len, std::ptr::null_mut()) } != 15700;
    }
    #[cfg(not(windows))]
    false
}

pub fn local_minutes() -> Option<u32> {
    #[cfg(windows)]
    {
        let mut t: windows_sys::Win32::Foundation::SYSTEMTIME = unsafe { std::mem::zeroed() };
        unsafe { windows_sys::Win32::System::SystemInformation::GetLocalTime(&mut t) };
        return Some(t.wHour as u32 * 60 + t.wMinute as u32);
    }
    #[cfg(not(windows))]
    {
        let out = Command::new("date").arg("+%H %M").stdin(Stdio::null()).stderr(Stdio::null()).output().ok()?;
        let text = String::from_utf8_lossy(&out.stdout).to_string();
        let mut it = text.split_whitespace();
        let h: u32 = it.next()?.parse().ok()?;
        let m: u32 = it.next()?.parse().ok()?;
        Some(h * 60 + m)
    }
}

pub fn fullscreen_app_running() -> bool {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::Foundation::RECT;
        use windows_sys::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST};
        use windows_sys::Win32::UI::WindowsAndMessaging::{GetClassNameW, GetForegroundWindow, GetWindowRect, GetWindowThreadProcessId};
        let hwnd = GetForegroundWindow();
        if hwnd.is_null() {
            return false;
        }
        let mut name = [0u16; 64];
        let n = GetClassNameW(hwnd, name.as_mut_ptr(), 64) as usize;
        let class = String::from_utf16_lossy(&name[..n.min(64)]);
        if matches!(class.as_str(), "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd") {
            return false;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, &mut pid);
        if pid == std::process::id() {
            return false;
        }
        let mut r: RECT = std::mem::zeroed();
        if GetWindowRect(hwnd, &mut r) == 0 {
            return false;
        }
        let mon = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
        let mut mi: MONITORINFO = std::mem::zeroed();
        mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        if GetMonitorInfoW(mon, &mut mi) == 0 {
            return false;
        }
        let m = mi.rcMonitor;
        return r.left <= m.left && r.top <= m.top && r.right >= m.right && r.bottom >= m.bottom;
    }
    #[cfg(not(windows))]
    false
}

pub fn started_by_windows() -> bool {
    std::env::current_exe().ok().and_then(|p| p.file_stem().map(|s| s.to_string_lossy().ends_with("-startup"))).unwrap_or(false)
}

#[cfg(windows)]
pub fn set_autostart(enable: bool) -> bool {
    if is_packaged() {
        return true;
    }
    let key = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
    let mut cmd = Command::new("reg.exe");
    if enable {
        let Ok(exe) = std::env::current_exe() else { return false };
        let value = format!("\"{}\" --background", exe.display());
        cmd.args(["add", key, "/v", "KissRedPresence", "/t", "REG_SZ", "/d", &value, "/f"]);
    } else {
        cmd.args(["delete", key, "/v", "KissRedPresence", "/f"]);
    }
    hide(&mut cmd).stdout(Stdio::null()).stderr(Stdio::null()).status().map(|s| s.success()).unwrap_or(false) || !enable
}
#[cfg(target_os = "macos")]
pub fn set_autostart(enable: bool) -> bool {
    let Some(home) = std::env::var_os("HOME").map(PathBuf::from) else { return false };
    let plist = home.join("Library/LaunchAgents/red.kiss.presence.plist");
    if !enable {
        let _ = std::fs::remove_file(&plist);
        return true;
    }
    let Ok(exe) = std::env::current_exe() else { return false };
    let body = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n<plist version=\"1.0\"><dict>\n<key>Label</key><string>red.kiss.presence</string>\n<key>ProgramArguments</key><array><string>{}</string><string>--background</string></array>\n<key>RunAtLoad</key><true/>\n</dict></plist>\n",
        exe.display().to_string().replace('&', "&amp;").replace('<', "&lt;")
    );
    if let Some(dir) = plist.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    std::fs::write(plist, body).is_ok()
}
#[cfg(all(unix, not(target_os = "macos")))]
pub fn set_autostart(enable: bool) -> bool {
    let base = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")));
    let Some(base) = base else { return false };
    let file = base.join("autostart/kiss-red-presence.desktop");
    if !enable {
        let _ = std::fs::remove_file(&file);
        return true;
    }
    let Ok(exe) = std::env::current_exe() else { return false };
    let body = format!("[Desktop Entry]\nType=Application\nName=kiss.red presence\nExec=\"{}\" --background\nX-GNOME-Autostart-enabled=true\n", exe.display());
    if let Some(dir) = file.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    std::fs::write(file, body).is_ok()
}
#[cfg(not(any(windows, unix)))]
pub fn set_autostart(_enable: bool) -> bool {
    false
}

pub fn open_url(url: &str) {
    if !(url.starts_with("https://") || url.starts_with("http://")) || url.chars().any(|c| c.is_control()) {
        return;
    }
    #[cfg(windows)]
    {
        let mut cmd = Command::new(system32("rundll32.exe"));
        cmd.args(["url.dll,FileProtocolHandler", url]);
        let _ = hide(&mut cmd).spawn();
    }
    #[cfg(target_os = "macos")]
    let _ = Command::new("open").arg(url).spawn();
    #[cfg(all(unix, not(target_os = "macos")))]
    let _ = Command::new("xdg-open").arg(url).stdout(Stdio::null()).stderr(Stdio::null()).spawn();
}


pub fn log(msg: &str) {
    let p = config_path().with_file_name("log.txt");
    if let Some(dir) = p.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if std::fs::metadata(&p).map(|m| m.len() > 100_000).unwrap_or(false) {
        let _ = std::fs::remove_file(&p);
    }
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    use std::io::Write;
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(p) {
        let _ = writeln!(f, "[{secs}] v{} {msg}", env!("CARGO_PKG_VERSION"));
    }
}

pub fn alert(msg: &str) {
    log(msg);
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONERROR, MB_OK};
        let w = |s: &str| -> Vec<u16> { s.encode_utf16().chain(std::iter::once(0)).collect() };
        unsafe {
            MessageBoxW(std::ptr::null_mut(), w(msg).as_ptr(), w("kiss.red presence").as_ptr(), MB_OK | MB_ICONERROR);
        }
    }
    #[cfg(not(windows))]
    eprintln!("{msg}");
}

pub fn retire_old_copy() {
    use std::io::{Read, Write};
    use std::net::{SocketAddr, TcpStream};
    let addr: SocketAddr = ([127, 0, 0, 1], 47821).into();
    let Ok(mut s) = TcpStream::connect_timeout(&addr, Duration::from_millis(400)) else { return };
    let body = "{}";
    let req = format!("POST /api/quit HTTP/1.1\r\nHost: 127.0.0.1:47821\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
    let _ = s.set_read_timeout(Some(Duration::from_secs(2)));
    let _ = s.write_all(req.as_bytes());
    let mut sink = [0u8; 256];
    let _ = s.read(&mut sink);
    log("asked an older copy to quit");
    for _ in 0..20 {
        thread::sleep(Duration::from_millis(250));
        if TcpStream::connect_timeout(&addr, Duration::from_millis(200)).is_err() {
            return;
        }
    }
}

pub fn save_pending(handle: &str) {
    let p = config_path().with_file_name("link.txt");
    if let Some(dir) = p.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let _ = std::fs::write(p, handle);
}

pub fn take_pending() -> Option<String> {
    let p = config_path().with_file_name("link.txt");
    let text = std::fs::read_to_string(&p).ok()?;
    let _ = std::fs::remove_file(&p);
    let h = crate::logic::clean_handle(&text);
    crate::logic::is_handle(&h).then_some(h)
}

pub fn register_protocol() {
    #[cfg(windows)]
    {
        if is_packaged() {
            return;
        }
        let Ok(exe) = std::env::current_exe() else { return };
        let base = r"HKCU\Software\Classes\kiss-red";
        let command = format!("\"{}\" \"%1\"", exe.display());
        let rows: [(&str, Vec<&str>); 3] = [
            (base, vec!["/ve", "/d", "URL:kiss.red"]),
            (base, vec!["/v", "URL Protocol", "/d", ""]),
            (r"HKCU\Software\Classes\kiss-red\shell\open\command", vec!["/ve", "/d", &command]),
        ];
        for (key, extra) in rows {
            let mut cmd = Command::new("reg.exe");
            cmd.args(["add", key]).args(extra).arg("/f");
            let _ = hide(&mut cmd).stdout(Stdio::null()).stderr(Stdio::null()).status();
        }
    }
}
