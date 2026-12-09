//! Frameworks loaded when first needed. A process that needs none, such as
//! the Keeper, carries none: linked, AppKit, Metal, CoreText and
//! QuartzCore cost an empty process 4.8 MB of memory (measured).

use std::ffi::{CStr, CString, c_char, c_int, c_void};

unsafe extern "C" {
    fn dlopen(path: *const c_char, mode: c_int) -> *mut c_void;
    fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
    fn dlerror() -> *const c_char;
}

const RTLD_NOW: c_int = 0x2;
const RTLD_GLOBAL: c_int = 0x8;

/// Opens a framework, or says why it could not be opened.
pub fn open(path: &CStr) -> Result<*mut c_void, String> {
    // SAFETY: a NUL-terminated path.
    let handle = unsafe { dlopen(path.as_ptr(), RTLD_NOW | RTLD_GLOBAL) };
    if handle.is_null() {
        // SAFETY: dlerror describes the last failure, or returns null.
        let error = unsafe { dlerror() };
        let reason = if error.is_null() {
            "unknown".into()
        } else {
            // SAFETY: a NUL-terminated message.
            unsafe { CStr::from_ptr(error) }.to_string_lossy().into_owned()
        };
        return Err(format!("cannot open {path:?}: {reason}"));
    }
    Ok(handle)
}

/// The address of a symbol of an open framework.
pub fn symbol(handle: *mut c_void, name: &str) -> Result<*mut c_void, String> {
    let c = CString::new(name).map_err(|_| format!("bad symbol name {name:?}"))?;
    // SAFETY: an open handle and a NUL-terminated name.
    let address = unsafe { dlsym(handle, c.as_ptr()) };
    if address.is_null() { Err(format!("{name} not found")) } else { Ok(address) }
}

/// Declares the C functions and constants of a framework, as a table
/// filled when it is loaded. The signatures are copied from the SDK's
/// headers.
macro_rules! framework {
    (
        $(#[$meta:meta])*
        pub struct $name:ident = $path:literal;
        fn {
            $(fn $f:ident($($arg:ident: $ty:ty),* $(,)?) $(-> $ret:ty)?;)*
        }
        const {
            $($c:ident: $cty:ty;)*
        }
    ) => {
        $(#[$meta])*
        #[allow(non_snake_case)]
        pub struct $name {
            $(pub $f: unsafe extern "C" fn($($ty),*) $(-> $ret)?,)*
            $(pub $c: $cty,)*
        }

        impl $name {
            pub fn load() -> Result<Self, String> {
                let handle = $crate::dl::open($path)?;
                Ok($name {
                    $(
                        // SAFETY: the symbol is this function, with the
                        // signature its header declares.
                        $f: unsafe {
                            std::mem::transmute::<*mut std::ffi::c_void, unsafe extern "C" fn($($ty),*) $(-> $ret)?>(
                                $crate::dl::symbol(handle, stringify!($f))?,
                            )
                        },
                    )*
                    $(
                        // SAFETY: the symbol is a constant of this type, set
                        // before the framework's first use.
                        $c: unsafe { *($crate::dl::symbol(handle, stringify!($c))? as *const $cty) },
                    )*
                })
            }
        }

        impl std::fmt::Debug for $name {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str(stringify!($name))
            }
        }
    };
}

pub(crate) use framework;
