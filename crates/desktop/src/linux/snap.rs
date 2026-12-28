//! A picture of another app's window, by the desktop's own way: the
//! screenshot portal (org.freedesktop.portal.Screenshot), which shows its
//! person what it takes and lets them choose a window or a part of the
//! screen. No desktop here tells one app what another's windows are, or
//! lets it hold a key in every app: `moonship picture`, given a key in the
//! desktop's own settings, is that key.
use super::*;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

#[path = "../../snap.rs"]
mod shared;
pub use shared::*;

/// What GLib says went wrong.
#[repr(C)]
struct Error {
    domain: u32,
    code: i32,
    message: *const c_char,
}

type Told = extern "C" fn(Ptr, *const c_char, *const c_char, *const c_char, *const c_char, Ptr, Ptr);

library!(c"libgio-2.0.so.0",
    g_bus_get_sync(kind: i32, cancellable: Ptr, error: *mut *mut Error) -> Ptr;
    g_dbus_connection_get_unique_name(bus: Ptr) -> *const c_char;
    g_dbus_connection_signal_subscribe(bus: Ptr, sender: *const c_char, interface: *const c_char, member: *const c_char, object: *const c_char, first: *const c_char, flags: u32, told: Told, data: Ptr, free: Ptr) -> u32;
    g_dbus_connection_signal_unsubscribe(bus: Ptr, subscription: u32);
    g_dbus_connection_call_sync(bus: Ptr, whose: *const c_char, object: *const c_char, interface: *const c_char, method: *const c_char, parameters: Ptr, reply: *const c_char, flags: i32, timeout: i32, cancellable: Ptr, error: *mut *mut Error) -> Ptr;
    g_main_context_new() -> Ptr;
    g_main_context_push_thread_default(context: Ptr);
    g_main_context_pop_thread_default(context: Ptr);
    g_main_context_iteration(context: Ptr, wait: i32) -> i32;
    g_main_context_unref(context: Ptr);
    g_variant_parse(kind: *const c_char, text: *const c_char, end: *const c_char, next: Ptr, error: *mut *mut Error) -> Ptr;
    g_variant_get_child_value(value: Ptr, at: usize) -> Ptr;
    g_variant_lookup_value(dictionary: Ptr, key: *const c_char, kind: *const c_char) -> Ptr;
    g_variant_get_uint32(value: Ptr) -> u32;
    g_variant_get_string(value: Ptr, length: *mut usize) -> *const c_char;
    g_variant_unref(value: Ptr);
    g_filename_from_uri(uri: *const c_char, host: Ptr, error: *mut *mut Error) -> *mut c_char;
    g_object_unref(object: Ptr);
    g_error_free(error: *mut Error);
    g_free(memory: Ptr);
);

const PORTAL: &CStr = c"org.freedesktop.portal.Desktop";
const DESKTOP: &CStr = c"/org/freedesktop/portal/desktop";
/// The bus of the person's session (`G_BUS_TYPE_SESSION`).
const SESSION: i32 = 2;
/// How long the portal may take to say it is there, and that it began, in
/// milliseconds; how long its person takes to choose is theirs.
const SAYS: i32 = 5_000;
/// What a request ends with: a picture, or its person called it off.
const DONE: u32 = 0;
const CALLED_OFF: u32 = 1;

pub fn pictures_allowed() -> bool {
    true
}

pub fn words_allowed() -> bool {
    false
}

/// No app is told which other has the keys.
pub fn front() -> Option<(i32, String)> {
    None
}

/// No app may hold a key of every other's.
pub fn everywhere(_: Option<(&str, Option<u16>, usize)>, _: isize) -> Result<(), String> {
    Ok(())
}

/// An object of GLib's this side owns, let go of when dropped.
struct Owned(Ptr, unsafe fn(Ptr));

impl Owned {
    fn of(object: Ptr, free: unsafe fn(Ptr)) -> Option<Owned> {
        (!object.is_null()).then_some(Owned(object, free))
    }
}

impl Drop for Owned {
    fn drop(&mut self) {
        // SAFETY: owned, and let go of once, by the function of its kind.
        unsafe { (self.1)(self.0) }
    }
}

/// What GLib said of a call that failed, and lets go of it.
unsafe fn said(error: *mut Error) -> String {
    if error.is_null() {
        return "unknown error".into();
    }
    // SAFETY: an error a call returned, read before it is freed.
    unsafe {
        let words = text((*error).message);
        g_error_free(error);
        words
    }
}

/// What the portal says of a request once it is over.
#[derive(Default)]
struct Answer(Option<(u32, Option<String>)>);

extern "C" fn answered(_: Ptr, _: *const c_char, _: *const c_char, _: *const c_char, _: *const c_char, parameters: Ptr, data: Ptr) {
    // SAFETY: the signal's own values, (ua{sv}) by the filter it is told
    // through, and the answer `ask` waits for, on this same thread.
    unsafe {
        let answer = &mut *data.cast::<Answer>();
        let (Some(code), Some(results)) = (Owned::of(g_variant_get_child_value(parameters, 0), g_variant_unref), Owned::of(g_variant_get_child_value(parameters, 1), g_variant_unref)) else { return };
        let uri = Owned::of(g_variant_lookup_value(results.0, c"uri".as_ptr(), c"s".as_ptr()), g_variant_unref);
        answer.0 = Some((g_variant_get_uint32(code.0), uri.map(|uri| text(g_variant_get_string(uri.0, ptr::null_mut())))));
    }
}

/// Asks the desktop for a picture its person chooses, and copies it to `to`.
/// It waits for them, on a thread of its own. What is on a picture nobody
/// tells here: neither an app nor a title.
pub fn take(_: Option<(i32, String)>, to: &Path, _: usize, _: bool) -> Result<Taken, Refused> {
    let taken = ask()?;
    std::fs::copy(&taken, to).map_err(|e| Refused::Failed(e.to_string()))?;
    Ok(Taken::default())
}

fn ask() -> Result<PathBuf, Refused> {
    if handle(c"libgio-2.0.so.0") == 0 {
        return Err(Refused::NoWay);
    }
    // SAFETY: GLib's own objects, each let go of once and used on this thread
    // alone; the answer outlives what is told into it, as the context it is
    // told by is run and ended here.
    unsafe {
        let mut error = ptr::null_mut();
        let Some(bus) = Owned::of(g_bus_get_sync(SESSION, ptr::null_mut(), &mut error), g_object_unref) else {
            drop(said(error));
            return Err(Refused::NoWay);
        };
        let has = |values: &CStr| call(bus.0, c"org.freedesktop.DBus.Properties", c"Get", values);
        if has(c"('org.freedesktop.portal.Screenshot', 'version')").is_err() {
            return Err(Refused::NoWay);
        }
        let Some(context) = Owned::of(g_main_context_new(), g_main_context_unref) else { return Err(Refused::NoWay) };
        g_main_context_push_thread_default(context.0);
        let answer = wait(bus.0, context.0);
        g_main_context_pop_thread_default(context.0);
        match answer? {
            (DONE, Some(uri)) => {
                let mut error = ptr::null_mut();
                let Some(path) = Owned::of(g_filename_from_uri(name(&uri).as_ptr(), ptr::null_mut(), &mut error).cast(), g_free) else { return Err(Refused::Failed(said(error))) };
                use std::os::unix::ffi::OsStrExt;
                Ok(PathBuf::from(std::ffi::OsStr::from_bytes(CStr::from_ptr(path.0.cast_const().cast()).to_bytes())))
            }
            (CALLED_OFF, _) => Err(Refused::CalledOff),
            _ => Err(Refused::Failed("the desktop gave no picture".into())),
        }
    }
}

/// Calls the portal and gives what it answers.
///
/// # Safety
/// `bus` must be a live connection, and `values` what the method takes, as
/// GLib writes them.
unsafe fn call(bus: Ptr, interface: &CStr, method: &CStr, values: &CStr) -> Result<Owned, String> {
    let mut error = ptr::null_mut();
    // SAFETY: as this function's own; the values are owned here and let go of
    // once the call is over.
    unsafe {
        let values = Owned::of(g_variant_parse(ptr::null(), values.as_ptr(), ptr::null(), ptr::null_mut(), &mut error), g_variant_unref).ok_or_else(|| said(error))?;
        let answer = g_dbus_connection_call_sync(bus, PORTAL.as_ptr(), DESKTOP.as_ptr(), interface.as_ptr(), method.as_ptr(), values.0, ptr::null(), 0, SAYS, ptr::null_mut(), &mut error);
        Owned::of(answer, g_variant_unref).ok_or_else(|| said(error))
    }
}

/// Begins the request, listening for its end first, as that may come before
/// the portal says it began; then waits for its person.
///
/// # Safety
/// `bus` must be a live connection, and `context` the one of this thread.
unsafe fn wait(bus: Ptr, context: Ptr) -> Result<(u32, Option<String>), Refused> {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let token = format!("moonship{}_{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed));
    let mut answer = Box::new(Answer::default());
    let data: *mut Answer = &mut *answer;
    // SAFETY: the answer lives until both subscriptions ended, and what is
    // told is told in `g_main_context_iteration` alone.
    unsafe {
        let subscribe = |object: &CStr| {
            g_dbus_connection_signal_subscribe(bus, PORTAL.as_ptr(), c"org.freedesktop.portal.Request".as_ptr(), c"Response".as_ptr(), object.as_ptr(), ptr::null(), 0, answered, data.cast(), ptr::null_mut())
        };
        let mine = text(g_dbus_connection_get_unique_name(bus)).trim_start_matches(':').replace('.', "_");
        let expected = name(&format!("/org/freedesktop/portal/desktop/request/{mine}/{token}"));
        let mut told = vec![subscribe(&expected)];
        let begun = call(bus, c"org.freedesktop.portal.Screenshot", c"Screenshot", &name(&format!("('', {{'handle_token': <'{token}'>, 'interactive': <true>}})")));
        let refused = match begun {
            Ok(begun) => {
                // A portal of before names the request itself.
                let named = Owned::of(g_variant_get_child_value(begun.0, 0), g_variant_unref).map(|named| name(&text(g_variant_get_string(named.0, ptr::null_mut()))));
                if let Some(named) = named.filter(|named| *named != expected) {
                    told.push(subscribe(&named));
                }
                None
            }
            Err(reason) => Some(Refused::Failed(reason)),
        };
        while refused.is_none() && (*data).0.is_none() {
            g_main_context_iteration(context, 1);
        }
        for one in told {
            g_dbus_connection_signal_unsubscribe(bus, one);
        }
        // What was told of it before it ended is let go of here, while the
        // answer still lives.
        while g_main_context_iteration(context, 0) != 0 {}
        match refused {
            Some(refused) => Err(refused),
            None => (*data).0.take().ok_or_else(|| Refused::Failed("the desktop gave no picture".into())),
        }
    }
}
