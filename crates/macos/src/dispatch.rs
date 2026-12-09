//! Grand Central Dispatch, part of libSystem: how another thread asks the
//! main thread to run something.

use std::ffi::c_void;

unsafe extern "C" {
    /// The main queue: `dispatch_get_main_queue()` is its address.
    static _dispatch_main_q: u8;
    fn dispatch_async_f(queue: *const c_void, context: *mut c_void, work: extern "C" fn(*mut c_void));
}

/// Runs `work(context)` on the main thread, soon.
///
/// # Safety
/// `work` must be safe to call with `context` on the main thread.
pub unsafe fn main_async(context: *mut c_void, work: extern "C" fn(*mut c_void)) {
    // SAFETY: the main queue lives forever; the caller vouches for the work.
    unsafe { dispatch_async_f((&raw const _dispatch_main_q).cast(), context, work) }
}
