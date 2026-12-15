//! Keep GTK, Pango and the OpenGL driver out of the CLI's startup path.
//! Resolve only the libraries an operation uses. Symbols have the C ABI
//! of GTK 4.14, Pango 1.50, libpng 1.6 and OpenGL 3.3.
use std::ffi::{CStr, CString, c_char, c_void};
use std::ptr;

type Ptr = *mut c_void;

unsafe extern "C" {
    fn dlopen(name: *const c_char, flags: i32) -> Ptr;
    fn dlsym(handle: Ptr, symbol: *const c_char) -> Ptr;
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

mod checksum {
    use super::Ptr;

    library!(c"libglib-2.0.so.0",
        g_checksum_new(kind: i32) -> Ptr;
        g_checksum_update(checksum: Ptr, data: *const u8, len: isize);
        g_checksum_get_digest(checksum: Ptr, buffer: *mut u8, len: *mut usize);
        g_checksum_free(checksum: Ptr);
    );

    /// GLib keeps the digest state in the checksum itself. A worker finishing
    /// a read as GTK shuts down need not rely on a global crypto provider.
    pub fn sha256(data: &[u8]) -> [u8; 32] {
        const G_CHECKSUM_SHA256: i32 = 2;
        let mut digest = [0; 32];
        let mut len = digest.len();
        // SAFETY: the input slice fits in gssize. This call owns the checksum
        // and the output buffer holds exactly one SHA-256 digest.
        unsafe {
            let checksum = g_checksum_new(G_CHECKSUM_SHA256);
            assert!(!checksum.is_null(), "GLib needs SHA-256 support");
            g_checksum_update(checksum, data.as_ptr(), data.len() as isize);
            g_checksum_get_digest(checksum, digest.as_mut_ptr(), &mut len);
            g_checksum_free(checksum);
        }
        assert_eq!(len, digest.len());
        digest
    }
}
pub use checksum::sha256;

pub mod browser;
pub mod color;
pub mod font;
pub mod graphics;
pub mod notify;
pub mod plist;
pub mod png;
pub mod sound;
pub mod window;
