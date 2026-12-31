//! Keep GTK, Pango and the OpenGL driver out of the CLI's startup path.
//! Resolve only the libraries an operation uses. Symbols have the C ABI
//! of GTK 4.14, Pango 1.50, libpng 1.6 and OpenGL 3.3.
use std::ffi::{CStr, CString, c_char, c_void};
use std::ptr;

type Ptr = *mut c_void;

unsafe extern "C" {
    fn dlopen(name: *const c_char, flags: i32) -> Ptr;
    fn dlsym(handle: Ptr, symbol: *const c_char) -> Ptr;
    // glibc's own.
    #[cfg(target_env = "gnu")]
    fn malloc_trim(pad: usize) -> i32;
    fn _exit(code: i32) -> !;
}

/// Ends the process at once, with nothing unloaded: the way out of a
/// process that drew on the screen. On the usual way the C library closes
/// the OpenGL driver while, where the screen is drawn in software, Mesa's
/// threads are still at work in it, and the App would crash as it goes.
/// What is still to be written must be written before.
pub fn leave(code: i32) -> ! {
    // SAFETY: it takes a number and does not come back.
    unsafe { _exit(code) }
}

fn open(name: &CStr) -> usize {
    // SAFETY: the name is terminated. Libraries stay open for the
    // lifetime of every cached function pointer.
    unsafe { dlopen(name.as_ptr(), 1) as usize }
}

macro_rules! library {
    ($lib:literal, $($fn:ident($($arg:ident: $ty:ty),* $(,)?) $(-> $out:ty)?;)+) => {
        $(
            #[allow(non_snake_case, clippy::too_many_arguments)]
            unsafe fn $fn($($arg: $ty),*) $(-> $out)? {
                type Call = unsafe extern "C" fn($($ty),*) $(-> $out)?;
                static SYMBOL: std::sync::OnceLock<Call> = std::sync::OnceLock::new();
                let call = SYMBOL.get_or_init(|| {
                    let handle = super::handle($lib);
                    assert_ne!(handle, 0, "missing system library {:?}", $lib);
                    // SAFETY: static C string and handle kept open. The
                    // declaration at the invocation supplies the ABI.
                    let ptr = unsafe { super::dlsym(handle as super::Ptr, concat!(stringify!($fn), "\0").as_ptr().cast()) };
                    assert!(!ptr.is_null(), "missing symbol {}", stringify!($fn));
                    unsafe { std::mem::transmute::<super::Ptr, Call>(ptr) }
                });
                // SAFETY: same preconditions as the C call.
                unsafe { call($($arg),*) }
            }
        )+
    };
}

fn handle(name: &'static CStr) -> usize {
    use std::sync::Mutex;
    static LOADED: Mutex<Vec<(&CStr, usize)>> = Mutex::new(Vec::new());
    let mut libraries = LOADED.lock().unwrap();
    if let Some((_, handle)) = libraries.iter().find(|(n, _)| *n == name) {
        return *handle;
    }
    let handle = open(name);
    libraries.push((name, handle));
    handle
}

fn name(text: &str) -> CString {
    CString::new(text).unwrap_or_default()
}

unsafe fn text(s: *const c_char) -> String {
    if s.is_null() {
        return String::new();
    }
    // SAFETY: callers pass a terminated string still owned by GTK.
    unsafe { CStr::from_ptr(s).to_string_lossy().into_owned() }
}

pub fn autoreleasepool<T>(body: impl FnOnce() -> T) -> T {
    body()
}

pub mod browser;
pub mod canvas;
pub mod color;
pub mod drag;
pub mod film;
pub mod font;
pub mod graphics;
pub mod notify;
pub mod pdf;
pub mod svg;
pub mod plist;
pub mod png;
pub mod secret;
pub mod snap;
pub mod sound;
pub mod spell;
pub mod trash;
pub mod glass;
pub mod web;
mod tip;
pub mod window;
