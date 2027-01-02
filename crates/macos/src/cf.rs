//! Core Foundation objects, and the Foundation and AppKit methods the App
//! sends.

use std::ffi::{CStr, c_char};
use std::path::Path;
use std::ptr::NonNull;

use crate::frameworks::{CFTypeRef, UTF8, loaded, os};
use crate::objc::{Id, methods};

/// A Core Foundation object this side owns, released when dropped. Many
/// are also Objective-C objects ("toll-free bridged").
#[derive(Debug)]
pub struct Cf(NonNull<std::ffi::c_void>);

impl Cf {
    /// Takes over an object the caller owns, as Create and Copy functions
    /// return; None for null.
    ///
    /// # Safety
    /// The caller must own a reference to `object`, which this takes over.
    pub unsafe fn take(object: CFTypeRef) -> Option<Cf> {
        NonNull::new(object.cast_mut()).map(Cf)
    }

    /// Retains an object the caller does not own; None for null.
    ///
    /// # Safety
    /// `object` must be null or a live Core Foundation object.
    pub unsafe fn retain(object: CFTypeRef) -> Option<Cf> {
        if object.is_null() {
            return None;
        }
        // SAFETY: a live object; the frameworks are loaded, since it exists.
        NonNull::new(unsafe { (loaded().cf.CFRetain)(object) }.cast_mut()).map(Cf)
    }

    pub fn as_ptr(&self) -> CFTypeRef {
        self.0.as_ptr()
    }

    /// The object as an Objective-C object, for those bridged.
    pub fn as_id(&self) -> Id {
        self.0.as_ptr().cast()
    }
}

impl Clone for Cf {
    fn clone(&self) -> Self {
        // SAFETY: this holds a reference, so the object is alive.
        unsafe { (loaded().cf.CFRetain)(self.as_ptr()) };
        Cf(self.0)
    }
}

impl Drop for Cf {
    fn drop(&mut self) {
        // SAFETY: this holds a reference, which it gives up.
        unsafe { (loaded().cf.CFRelease)(self.as_ptr()) }
    }
}

/// The bytes of a `CFData`, copied; none of anything else.
pub fn bytes(data: &Cf) -> Vec<u8> {
    let Ok(os) = os() else { return Vec::new() };
    // SAFETY: a live object, asked its kind before it is read as data; its
    // bytes are read within their length while it lives.
    unsafe {
        if (os.cf.CFGetTypeID)(data.as_ptr()) != (os.cf.CFDataGetTypeID)() {
            return Vec::new();
        }
        let (start, length) = ((os.cf.CFDataGetBytePtr)(data.as_ptr()), (os.cf.CFDataGetLength)(data.as_ptr()));
        if start.is_null() || length <= 0 {
            return Vec::new();
        }
        std::slice::from_raw_parts(start, length as usize).to_vec()
    }
}

/// A string, which is also an `NSString`.
pub fn string(text: &str) -> Result<Cf, String> {
    let os = os()?;
    // Of bytes macOS takes a byte order mark away that comes first, as in many a
    // file of Windows. The string was shorter then than all who count in it took
    // it to be, and a font given to its last letter ended the App.
    let s = if text.starts_with('\u{feff}') {
        let letters: Vec<u16> = text.encode_utf16().collect();
        // SAFETY: as many UTF-16 units as are given, which it copies.
        unsafe { (os.cf.CFStringCreateWithCharacters)(std::ptr::null(), letters.as_ptr(), letters.len() as isize) }
    } else {
        // SAFETY: UTF-8 bytes of the given length.
        unsafe { (os.cf.CFStringCreateWithBytes)(std::ptr::null(), text.as_ptr(), text.len() as isize, UTF8, 0) }
    };
    // SAFETY: a Create function's result is owned.
    unsafe { Cf::take(s) }.ok_or_else(|| "cannot make a string".into())
}

/// Bytes, copied, which are also an `NSData`.
pub fn data(bytes: &[u8]) -> Result<Cf, String> {
    let os = os()?;
    // SAFETY: the bytes and their length, which CFDataCreate copies.
    let data = unsafe { (os.cf.CFDataCreate)(std::ptr::null(), bytes.as_ptr(), bytes.len() as isize) };
    // SAFETY: a Create function's result is owned.
    unsafe { Cf::take(data) }.ok_or_else(|| "cannot hold the bytes".into())
}

/// The identifier of the user's locale, as macOS has it, such as `tr_TR`:
/// through CoreFoundation alone, which any process may load without the
/// rest of the frameworks.
pub fn locale() -> Option<String> {
    let cf = crate::frameworks::CoreFoundation::load().ok()?;
    // SAFETY: an owned result of a Copy function; the identifier it holds,
    // read into a buffer of the length given, before the locale is let go.
    unsafe {
        let locale = (cf.CFLocaleCopyCurrent)();
        if locale.is_null() {
            return None;
        }
        let mut buffer = [0u8; 128];
        let read = (cf.CFStringGetCString)((cf.CFLocaleGetIdentifier)(locale), buffer.as_mut_ptr(), buffer.len() as isize, UTF8);
        (cf.CFRelease)(locale);
        let len = buffer.iter().position(|&b| b == 0).filter(|_| read != 0)?;
        String::from_utf8(buffer[..len].to_vec()).ok()
    }
}

/// A file URL, which is also an `NSURL`.
pub fn url(path: &Path) -> Result<Cf, String> {
    use std::os::unix::ffi::OsStrExt;
    let os = os()?;
    let bytes = path.as_os_str().as_bytes();
    // SAFETY: the path's bytes and their length.
    let url = unsafe { (os.cf.CFURLCreateFromFileSystemRepresentation)(std::ptr::null(), bytes.as_ptr(), bytes.len() as isize, 0) };
    // SAFETY: a Create function's result is owned.
    unsafe { Cf::take(url) }.ok_or_else(|| format!("cannot make a URL of {}", path.display()))
}

/// The text of an `NSString`.
///
/// # Safety
/// `string` must be nil or a live `NSString`.
pub unsafe fn text(string: Id) -> String {
    if string.is_null() {
        return String::new();
    }
    // SAFETY: a live NSString.
    let utf8 = unsafe { utf8_string(string) };
    if utf8.is_null() {
        return String::new();
    }
    // SAFETY: UTF8String returns a NUL-terminated string.
    unsafe { CStr::from_ptr(utf8) }.to_string_lossy().into_owned()
}

/// What an `NSError` says.
///
/// # Safety
/// `error` must be nil or a live `NSError`.
pub unsafe fn error_text(error: Id) -> String {
    if error.is_null() {
        return "unknown error".into();
    }
    // SAFETY: a live NSError, and the string it returns.
    unsafe { text(localized_description(error)) }
}

methods! {
    pub fn alloc() -> Id = Class c"NSObject" c"alloc";
    pub fn init() -> Id = Instance c"NSObject" c"init";
    fn utf8_string() -> *const c_char = Instance c"NSString" c"UTF8String";
    fn localized_description() -> Id = Instance c"NSError" c"localizedDescription";
    /// `+[NSNumber numberWithDouble:]`, autoreleased.
    pub fn number(value: f64) -> Id = Class c"NSNumber" c"numberWithDouble:";
    /// `+[NSFont monospacedSystemFontOfSize:weight:]`: SF Mono.
    pub fn monospaced_system_font(size: f64, weight: f64) -> Id = Class c"NSFont" c"monospacedSystemFontOfSize:weight:";
    /// `+[NSFont systemFontOfSize:weight:]`: SF Pro.
    pub fn system_font(size: f64, weight: f64) -> Id = Class c"NSFont" c"systemFontOfSize:weight:";
    /// `+[NSFont monospacedDigitSystemFontOfSize:weight:]`.
    pub fn digit_font(size: f64, weight: f64) -> Id = Class c"NSFont" c"monospacedDigitSystemFontOfSize:weight:";
}
