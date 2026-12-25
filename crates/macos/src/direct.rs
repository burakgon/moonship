//! The Direct listener and its settings window live in the desktop
//! process. Only the installed local App can load the signed adapter.
use std::ffi::{CString, c_void};
use std::os::unix::ffi::OsStrExt;
use std::sync::OnceLock;

type Perform = unsafe extern "C" fn(i32, *const u8) -> i32;
type Ask = unsafe extern "C" fn(*const u8, isize, *mut u8, isize) -> isize;
static ADAPTER: OnceLock<(Perform, Ask)> = OnceLock::new();

/// The most that Direct answers in one.
const MOST: usize = 64 << 10;

pub fn launch(installation: &[u8; 16]) -> Result<(), String> {
    let exe = std::env::current_exe().and_then(|path| path.canonicalize()).map_err(|e| e.to_string())?;
    let Some(macos) = exe.parent().filter(|path| path.ends_with("Contents/MacOS")) else {
        return Ok(());
    };
    let path = macos.join("../Frameworks/libMoonshipDirect.dylib");
    let path = CString::new(path.as_os_str().as_bytes()).map_err(|e| e.to_string())?;
    let lib = crate::dl::open(&path)?;
    let entry = crate::dl::symbol(lib, "moonship_direct_v1")?;
    // SAFETY: this versioned ABI is exported by the bundled Swift library.
    // Its handle is retained for the lifetime of the desktop process.
    let perform = unsafe { std::mem::transmute::<*mut c_void, Perform>(entry) };
    let entry = crate::dl::symbol(lib, "moonship_direct_ask_v1")?;
    // SAFETY: as above.
    let ask = unsafe { std::mem::transmute::<*mut c_void, Ask>(entry) };
    // SAFETY: the library checks the AppKit thread and copies exactly 16 bytes.
    if unsafe { perform(0, installation.as_ptr()) } != 1 {
        return Err("could not start Moonship Direct".into());
    }
    ADAPTER.set((perform, ask)).map_err(|_| "Direct already loaded".into())
}

/// Asks Direct for the card that connects a phone, or for its settings: one
/// JSON object each way, as `DirectInterface` has them. None where Direct does
/// not run in this App, or not on this thread, which is AppKit's.
pub fn ask(said: &str) -> Option<String> {
    let (_, ask) = ADAPTER.get()?;
    let mut answer = vec![0; MOST];
    // SAFETY: both buffers live as long as the call, which keeps neither, and
    // are as long as it is told.
    let length = unsafe { ask(said.as_ptr(), said.len().try_into().ok()?, answer.as_mut_ptr(), answer.len().try_into().ok()?) };
    answer.truncate(usize::try_from(length).ok()?);
    String::from_utf8(answer).ok()
}

fn perform(action: i32) -> bool {
    ADAPTER.get().is_some_and(|(call, _)| {
        // SAFETY: all commands except launch take a null pointer. The
        // adapter checks for the AppKit thread before accessing SwiftUI.
        unsafe { call(action, std::ptr::null()) == 1 }
    })
}

pub fn pair() -> bool { perform(2) }
pub fn shutdown() { perform(3); }
