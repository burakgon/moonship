//! The phones' way in: `draw/` as a library the apps carry, beside their
//! engine and apart from it, for this one catches what panics within.
use std::ffi::c_char;

/// Answers one asking, `length` bytes of JSON at `asked`, with a string
/// of JSON that [`moonship_draw_free`] takes back; null where it is no
/// text, or the system gives no room.
///
/// # Safety
/// `asked` points to `length` bytes that stay as they are through the call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn moonship_draw(asked: *const u8, length: usize) -> *mut c_char {
    if asked.is_null() || length > 1 << 20 {
        return std::ptr::null_mut();
    }
    // SAFETY: the caller's promise.
    let bytes = unsafe { std::slice::from_raw_parts(asked, length) };
    let Ok(text) = std::str::from_utf8(bytes).map(str::to_owned) else { return std::ptr::null_mut() };
    // A thread of its own, for the stack, and for a panic past every other
    // catch to end there.
    let drawing = std::thread::Builder::new().stack_size(moonship_draw::STACK).spawn(move || moonship_draw::answer(&text));
    let said = drawing.ok().and_then(|d| d.join().ok()).and_then(|said| std::ffi::CString::new(said).ok());
    said.map_or(std::ptr::null_mut(), std::ffi::CString::into_raw)
}

/// Takes an answer back.
///
/// # Safety
/// `said` came from [`moonship_draw`] and is given back once; null is
/// nothing.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn moonship_draw_free(said: *mut c_char) {
    if !said.is_null() {
        // SAFETY: the caller's promise.
        drop(unsafe { std::ffi::CString::from_raw(said) });
    }
}
