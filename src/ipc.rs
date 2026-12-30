use serde_json::{json, Value};
use std::io::Write;
use std::thread::sleep;
use std::time::{Duration, Instant};

pub const OP_HANDSHAKE: u32 = 0;
pub const OP_FRAME: u32 = 1;
pub const OP_CLOSE: u32 = 2;
pub const OP_PING: u32 = 3;
pub const OP_PONG: u32 = 4;
const MAX_FRAME: usize = 1 << 20;

pub fn encode_frame(op: u32, v: &Value) -> Vec<u8> {
    let body = v.to_string().into_bytes();
    let mut out = Vec::with_capacity(8 + body.len());
    out.extend_from_slice(&op.to_le_bytes());
    out.extend_from_slice(&(body.len() as u32).to_le_bytes());
    out.extend_from_slice(&body);
    out
}

pub fn take_frame(buf: &mut Vec<u8>) -> Result<Option<(u32, Value)>, ()> {
    if buf.len() < 8 {
        return Ok(None);
    }
    let op = u32::from_le_bytes([buf[0], buf[1], buf[2], buf[3]]);
    let len = u32::from_le_bytes([buf[4], buf[5], buf[6], buf[7]]) as usize;
    if len > MAX_FRAME {
        return Err(());
    }
    if buf.len() < 8 + len {
        return Ok(None);
    }
    let body: Vec<u8> = buf[8..8 + len].to_vec();
    buf.drain(..8 + len);
    Ok(Some((op, serde_json::from_slice(&body).unwrap_or(Value::Null))))
}

#[cfg(windows)]
mod platform {
    use std::fs::{File, OpenOptions};
    use std::io::{self, Read};
    use std::os::windows::io::AsRawHandle;

    extern "system" {
        fn PeekNamedPipe(h: *mut core::ffi::c_void, buf: *mut core::ffi::c_void, n: u32, read: *mut u32, avail: *mut u32, left: *mut u32) -> i32;
    }

    pub type Io = File;
    pub fn open(i: u32) -> io::Result<Io> {
        OpenOptions::new().read(true).write(true).open(format!(r"\\.\pipe\discord-ipc-{i}"))
    }
    pub fn read_available(io: &mut Io, out: &mut Vec<u8>) -> io::Result<()> {
        loop {
            let mut avail: u32 = 0;
            let ok = unsafe { PeekNamedPipe(io.as_raw_handle() as *mut _, core::ptr::null_mut(), 0, core::ptr::null_mut(), &mut avail, core::ptr::null_mut()) };
            if ok == 0 {
                return Err(io::Error::last_os_error());
            }
            if avail == 0 {
                return Ok(());
            }
            let mut tmp = vec![0u8; (avail as usize).min(8192)];
            let n = io.read(&mut tmp)?;
            if n == 0 {
                return Err(io::ErrorKind::UnexpectedEof.into());
            }
            out.extend_from_slice(&tmp[..n]);
        }
    }
}

#[cfg(unix)]
mod platform {
    use std::io::{self, Read};
    use std::os::unix::net::UnixStream;

    pub type Io = UnixStream;
    pub fn open(i: u32) -> io::Result<Io> {
        let base = std::env::var("XDG_RUNTIME_DIR").unwrap_or_else(|_| "/tmp".into());
        let s = UnixStream::connect(format!("{base}/discord-ipc-{i}"))?;
        s.set_nonblocking(true)?;
        Ok(s)
    }
    pub fn read_available(io: &mut Io, out: &mut Vec<u8>) -> io::Result<()> {
        let mut tmp = [0u8; 4096];
        loop {
            match io.read(&mut tmp) {
                Ok(0) => return Err(io::ErrorKind::UnexpectedEof.into()),
                Ok(n) => out.extend_from_slice(&tmp[..n]),
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => return Ok(()),
                Err(e) => return Err(e),
            }
        }
    }
}

pub struct Discord {
    client_id: String,
    io: Option<platform::Io>,
    buf: Vec<u8>,
    pub log: Vec<String>,
    pub user_id: String,
    pub answered: bool,
    pub rejected: bool,
    pub seen_name: Option<String>,
}

impl Discord {
    pub fn new(client_id: &str) -> Self {
        Discord { client_id: client_id.to_string(), io: None, buf: Vec::new(), log: Vec::new(), user_id: String::new(), answered: false, rejected: false, seen_name: None }
    }
    pub fn ready(&self) -> bool {
        self.io.is_some()
    }
    pub fn set_client_id(&mut self, id: &str) {
        if self.client_id != id {
            self.client_id = id.to_string();
            self.io = None;
        }
    }

    pub fn connect(&mut self) -> bool {
        for i in 0..10 {
            let Ok(mut io) = platform::open(i) else { continue };
            if io.write_all(&encode_frame(OP_HANDSHAKE, &json!({"v": 1, "client_id": self.client_id}))).is_err() {
                continue;
            }
            let mut buf = Vec::new();
            let start = Instant::now();
            let mut ready = false;
            let mut uid = String::new();
            'wait: while start.elapsed() < Duration::from_secs(5) {
                if platform::read_available(&mut io, &mut buf).is_err() {
                    break;
                }
                loop {
                    match take_frame(&mut buf) {
                        Ok(Some((OP_PING, v))) => {
                            let _ = io.write_all(&encode_frame(OP_PONG, &v));
                        }
                        Ok(Some((OP_CLOSE, v))) => {
                            self.log.push(format!("Discord closed the connection: {v}"));
                            break 'wait;
                        }
                        Ok(Some((OP_FRAME, v))) => {
                            if v["evt"] == "READY" {
                                uid = v["data"]["user"]["id"].as_str().unwrap_or("").to_string();
                                ready = true;
                                break 'wait;
                            }
                            if v["evt"] == "ERROR" {
                                self.log.push(format!("Discord error: {}", v["data"]));
                            }
                        }
                        Ok(Some(_)) => {}
                        Ok(None) => break,
                        Err(()) => break 'wait,
                    }
                }
                sleep(Duration::from_millis(50));
            }
            if ready {
                self.io = Some(io);
                self.user_id = uid;
                self.buf = buf;
                return true;
            }
        }
        false
    }

    pub fn pump(&mut self) -> bool {
        let Some(io) = self.io.as_mut() else { return false };
        if platform::read_available(io, &mut self.buf).is_err() {
            self.io = None;
            return false;
        }
        loop {
            match take_frame(&mut self.buf) {
                Ok(Some((OP_PING, v))) => {
                    if io.write_all(&encode_frame(OP_PONG, &v)).is_err() {
                        self.io = None;
                        return false;
                    }
                }
                Ok(Some((OP_CLOSE, _))) | Err(()) => {
                    self.io = None;
                    return false;
                }
                Ok(Some((OP_FRAME, v))) => {
                    if v["evt"] == "ERROR" {
                        self.log.push(format!("Discord error: {}", v["data"]));
                        self.rejected = true;
                        self.answered = true;
                    } else if v["cmd"] == "SET_ACTIVITY" {
                        self.seen_name = v["data"]["name"].as_str().map(|s| s.to_string());
                        self.answered = true;
                    }
                }
                Ok(Some(_)) => {}
                Ok(None) => return true,
            }
        }
    }

    pub fn set_activity(&mut self, activity: Option<&Value>) -> bool {
        if !self.pump() {
            return false;
        }
        self.answered = false;
        self.rejected = false;
        self.seen_name = None;
        let mut args = json!({"pid": std::process::id()});
        if let Some(a) = activity {
            args["activity"] = a.clone();
        }
        let frame = encode_frame(OP_FRAME, &json!({"cmd": "SET_ACTIVITY", "args": args, "nonce": nonce()}));
        let ok = self.io.as_mut().map(|io| io.write_all(&frame).is_ok()).unwrap_or(false);
        if !ok {
            self.io = None;
        }
        ok
    }

    pub fn close(&mut self) {
        self.io = None;
    }
}

fn nonce() -> String {
    let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    format!("{t}-{}", std::process::id())
}
