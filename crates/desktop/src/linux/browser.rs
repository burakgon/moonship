//! Load the Chromium host only from the Moonship installation.
use super::*;
use std::os::fd::IntoRawFd;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::net::UnixStream;
use std::sync::OnceLock;

type Action = unsafe extern "C" fn(Ptr, *const c_char, extern "C" fn(Ptr, u32, u32)) -> *const c_char;
type Submit = unsafe extern "C" fn(u32, *const u8, usize, i32);
static API: OnceLock<(Action, Submit)> = OnceLock::new();

pub fn prepare() -> Result<(), String> {
    let path = std::env::current_exe().map_err(|e| e.to_string())?;
    let Some(root) = path.parent().and_then(|bin| bin.parent()) else {
        return Ok(());
    };
    if !path.ends_with("moonship/bin/moonship") || !root.join("VERSION").is_file() {
        return Ok(());
    }
    let lib = root.join("lib/moonship/browser.so");
    if !lib.is_file() {
        return Ok(());
    }
    let lib = CString::new(lib.as_os_str().as_bytes()).map_err(|e| e.to_string())?;
    let handle = open(&lib) as Ptr;
    if handle.is_null() {
        return Err("cannot load the Chromium host".into());
    }
    // SAFETY: both entry points use the same versioned ABI as the
    // macOS adapter. The library stays loaded for the App's lifetime.
    let api = unsafe {
        let action = dlsym(handle, c"moonship_browser_action_v2".as_ptr());
        let submit = dlsym(handle, c"moonship_browser_submit_v1".as_ptr());
        if action.is_null() || submit.is_null() {
            return Err("incompatible Chromium host".into());
        }
        (
            std::mem::transmute::<Ptr, Action>(action),
            std::mem::transmute::<Ptr, Submit>(submit),
        )
    };
    API.set(api).map_err(|_| "Chromium already loaded".into())
}
pub fn available() -> bool {
    API.get().is_some()
}
pub(super) fn call(view: Ptr, action: &str) -> Result<String, String> {
    let api = API.get().ok_or("Chromium host unavailable")?;
    let action = CString::new(action).map_err(|e| e.to_string())?;
    let result = unsafe { api.0(view, action.as_ptr(), super::window::browser_event) };
    if result.is_null() {
        return Err("browser unavailable".into());
    }
    Ok(unsafe { text(result) })
}
/// Close Chromium before GTK destroys its parent window.
pub(super) fn quit(view: Ptr) {
    let _ = call(view, "quit");
}

pub fn submit(owner: u32, command: &[u8], reply: UnixStream) -> Result<(), String> {
    let api = API.get().ok_or("Chromium host unavailable")?;
    unsafe {
        api.1(owner, command.as_ptr(), command.len(), reply.into_raw_fd());
    }
    Ok(())
}
