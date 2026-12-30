pub enum Role {
    Second,
    First(Instance),
}

#[cfg(windows)]
pub struct Instance(usize);

#[cfg(windows)]
pub fn acquire() -> Role {
    use windows_sys::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS};
    use windows_sys::Win32::System::Threading::{CreateEventW, SetEvent};
    let name: Vec<u16> = "Local\\KissRedPresenceOpen".encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        let h = CreateEventW(std::ptr::null(), 0, 0, name.as_ptr());
        if h.is_null() {
            return Role::First(Instance(0));
        }
        if GetLastError() == ERROR_ALREADY_EXISTS {
            SetEvent(h);
            return Role::Second;
        }
        Role::First(Instance(h as usize))
    }
}

#[cfg(windows)]
impl Instance {
    pub fn listen(self, on_open: impl Fn() + Send + 'static) {
        use windows_sys::Win32::System::Threading::{WaitForSingleObject, INFINITE};
        if self.0 == 0 {
            return;
        }
        std::thread::spawn(move || loop {
            let r = unsafe { WaitForSingleObject(self.0 as _, INFINITE) };
            if r != 0 {
                return;
            }
            on_open();
        });
    }
}

#[cfg(unix)]
pub struct Instance(std::os::unix::net::UnixListener);

#[cfg(unix)]
pub fn acquire() -> Role {
    use std::io::Write;
    use std::os::unix::net::{UnixListener, UnixStream};
    let path = crate::sys::config_path().with_file_name("open.sock");
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Ok(mut s) = UnixStream::connect(&path) {
        let _ = s.write_all(b"open\n");
        return Role::Second;
    }
    let _ = std::fs::remove_file(&path);
    match UnixListener::bind(&path) {
        Ok(l) => Role::First(Instance(l)),
        Err(_) => Role::Second,
    }
}

#[cfg(unix)]
impl Instance {
    pub fn listen(self, on_open: impl Fn() + Send + 'static) {
        std::thread::spawn(move || {
            for s in self.0.incoming() {
                if s.is_ok() {
                    on_open();
                }
            }
        });
    }
}
