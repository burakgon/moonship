//! Grand Central Dispatch, part of libSystem: how another thread asks the
//! main thread to run something, now or later.

use std::ffi::c_void;
use std::time::Duration;

unsafe extern "C" {
    /// The main queue: `dispatch_get_main_queue()` is its address.
    static _dispatch_main_q: u8;
    fn dispatch_async_f(queue: *const c_void, context: *mut c_void, work: extern "C" fn(*mut c_void));
    fn dispatch_time(when: u64, delta: i64) -> u64;
    fn dispatch_after_f(when: u64, queue: *const c_void, context: *mut c_void, work: extern "C" fn(*mut c_void));
}

/// `DISPATCH_TIME_NOW`.
const NOW: u64 = 0;

/// Runs `work(context)` on the main thread, `delay` from now.
///
/// # Safety
/// `work` must be safe to call with `context` on the main thread.
pub unsafe fn main_after(delay: Duration, context: *mut c_void, work: extern "C" fn(*mut c_void)) {
    let delta = i64::try_from(delay.as_nanos()).unwrap_or(i64::MAX);
    // SAFETY: plain arithmetic on the clock; the main queue lives forever;
    // the caller vouches for the work.
    unsafe { dispatch_after_f(dispatch_time(NOW, delta), (&raw const _dispatch_main_q).cast(), context, work) }
}

/// Runs `work(context)` on the main thread, soon.
///
/// # Safety
/// `work` must be safe to call with `context` on the main thread.
pub unsafe fn main_async(context: *mut c_void, work: extern "C" fn(*mut c_void)) {
    // SAFETY: the main queue lives forever; the caller vouches for the work.
    unsafe { dispatch_async_f((&raw const _dispatch_main_q).cast(), context, work) }
}
