//! Moonship.app ships a native browser adapter alongside CEF.
//! Only the App loads it. The adapter starts CEF on first use.
use crate::objc::Id;
use std::ffi::{CStr, CString, c_char, c_void};
use std::os::fd::IntoRawFd;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::net::UnixStream;
use std::sync::OnceLock;

type Action = unsafe extern "C" fn(Id, *const c_char, extern "C" fn(Id, u32, u32)) -> *const c_char;
type Submit = unsafe extern "C" fn(*const c_char, u32, *const u8, usize, i32);
static ADAPTER: OnceLock<(Action, Submit)> = OnceLock::new();

/// Before AppKit creates NSApp, so that it can conform to CefAppProtocol.
pub fn prepare() -> Result<(), String> {
    let exe = std::env::current_exe().and_then(|path| path.canonicalize()).map_err(|e| e.to_string())?;
    let Some(macos) = exe.parent().filter(|path| path.ends_with("Contents/MacOS")) else { return Ok(()) };
    let path = macos.join("../Frameworks/MoonshipBrowser.dylib");
    if !path.is_file() {
        return Ok(());
    }
    let path = CString::new(path.as_os_str().as_bytes()).map_err(|e| e.to_string())?;
    let lib = crate::dl::open(&path)?;
    let action = crate::dl::symbol(lib, "moonship_browser_action_v2")?;
    let submit = crate::dl::symbol(lib, "moonship_browser_submit_v2")?;
    // SAFETY: the adapter ships inside our app. Its two versioned entry
    // points have these signatures and its handle lives for the process.
    let api = unsafe { (std::mem::transmute::<*mut c_void, Action>(action), std::mem::transmute::<*mut c_void, Submit>(submit)) };
    // SAFETY: the installation step takes no view and runs on the App's main thread.
    if unsafe { api.0(std::ptr::null_mut(), c"install".as_ptr(), crate::appkit::browser_event) }.is_null() {
        return Err("could not install the Chromium application delegate".into());
    }
    ADAPTER.set(api).map_err(|_| "browser already registered".into())
}

pub fn available() -> bool {
    ADAPTER.get().is_some()
}

pub(crate) fn call(view: Id, command: &str) -> Result<String, String> {
    let (action, _) = ADAPTER.get().ok_or("open Moonship.app to use Chromium")?;
    let command = CString::new(command).map_err(|e| e.to_string())?;
    // SAFETY: a live AppKit view on the main thread.
    // The return value stays alive through the next statement.
    let answer = unsafe { action(view, command.as_ptr(), crate::appkit::browser_event) };
    if answer.is_null() {
        return Err("browser unavailable".into());
    }
    // SAFETY: the adapter returns a NUL-terminated UTF-8 string.
    Ok(unsafe { CStr::from_ptr(answer) }.to_string_lossy().into_owned())
}

/// Has a page do what Terminal `owner` of `computer` asked for: the empty name
/// is this one. The answer goes to `reply`.
pub fn submit(computer: &str, owner: u32, command: &[u8], reply: UnixStream) -> Result<(), String> {
    let (_, submit) = ADAPTER.get().ok_or("browser unavailable")?;
    let computer = CString::new(computer).map_err(|e| e.to_string())?;
    // SAFETY: the adapter copies the name and the command before returning and
    // takes ownership of the reply socket, closing it even on cancellation.
    unsafe { submit(computer.as_ptr(), owner, command.as_ptr(), command.len(), reply.into_raw_fd()) };
    Ok(())
}
