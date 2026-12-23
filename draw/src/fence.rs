//! What the helper program shuts itself off from before it reads a word:
//! it can open no file and no connection, and start nothing.
use std::ffi::c_int;

#[repr(C)]
struct Limit {
    now: u64,
    most: u64,
}

unsafe extern "C" {
    fn setrlimit(what: c_int, limit: *const Limit) -> c_int;
}

fn limit(what: c_int, most: u64) -> bool {
    // SAFETY: the limit lives through the call, laid out as the system has
    // it: two numbers of 64 bits.
    unsafe { setrlimit(what, &Limit { now: most, most }) == 0 }
}

/// Shuts it off, once its threads run and before it reads anything. False
/// where the system would not: then it must not go on.
#[cfg(target_os = "macos")]
pub fn close() -> bool {
    use std::ffi::{c_char, CStr};
    const CORE: c_int = 4;
    const PROCESSES: c_int = 7;
    const FILES: c_int = 8;
    /// Nothing but computing: no file, no connection, no service of the
    /// system, no other program.
    const NOTHING: &CStr = c"(version 1)(deny default)";
    unsafe extern "C" {
        fn sandbox_init(profile: *const c_char, flags: u64, error: *mut *mut c_char) -> c_int;
    }
    let mut error = std::ptr::null_mut();
    limit(CORE, 0)
        && limit(PROCESSES, 0)
        && limit(FILES, 0)
        // SAFETY: the profile ends in a zero, and there is a place for the
        // error, which is not read.
        && unsafe { sandbox_init(NOTHING.as_ptr(), 0, &mut error) == 0 }
}

#[cfg(target_os = "linux")]
pub fn close() -> bool {
    const CORE: c_int = 4;
    const PROCESSES: c_int = 6;
    const FILES: c_int = 7;
    const MEMORY: c_int = 9;
    limit(CORE, 0) && limit(PROCESSES, 0) && limit(FILES, 0) && limit(MEMORY, 1 << 30) && calls()
}

/// Leaves it the few calls that computing and its two ends take, on every
/// thread it has; each other call is refused.
#[cfg(target_os = "linux")]
fn calls() -> bool {
    use std::ffi::{c_long, c_ulong};
    /// One step of the filter, as the kernel reads them.
    #[repr(C)]
    struct Step {
        code: u16,
        yes: u8,
        no: u8,
        k: u32,
    }
    #[repr(C)]
    struct Filter {
        count: u16,
        steps: *const Step,
    }
    unsafe extern "C" {
        fn prctl(what: c_int, ...) -> c_int;
        fn syscall(number: c_long, ...) -> c_long;
    }
    // What the processor is called, the number of `seccomp`, and those of:
    // read, write, readv, writev, close, mmap, munmap, mremap, mprotect,
    // madvise, brk, futex, exit, exit_group, sched_yield, clock_gettime,
    // nanosleep, clock_nanosleep, getrandom, rt_sigaction, rt_sigprocmask,
    // rt_sigreturn, sigaltstack.
    #[cfg(target_arch = "x86_64")]
    const HERE: (u32, c_long, [u32; 23]) = (0xc000_003e, 317, [0, 1, 19, 20, 3, 9, 11, 25, 10, 28, 12, 202, 60, 231, 24, 228, 35, 230, 318, 13, 14, 15, 131]);
    #[cfg(target_arch = "aarch64")]
    const HERE: (u32, c_long, [u32; 23]) = (0xc000_00b7, 277, [63, 64, 65, 66, 57, 222, 215, 216, 226, 233, 214, 98, 93, 94, 124, 113, 101, 115, 278, 134, 135, 139, 132]);
    const NO_NEW_PRIVILEGES: c_int = 38;
    const FILTER: c_ulong = 1;
    const EVERY_THREAD: c_ulong = 1;
    const LOAD: u16 = 0x20;
    const IS: u16 = 0x15;
    const ANSWER: u16 = 0x06;
    /// "Not permitted", and "go on".
    const REFUSED: u32 = 0x0005_0001;
    const ALLOWED: u32 = 0x7fff_0000;
    let (processor, seccomp, allowed) = HERE;
    let step = |code, yes, no, k| Step { code, yes, no, k };
    let mut steps = vec![step(LOAD, 0, 0, 4), step(IS, 1, 0, processor), step(ANSWER, 0, 0, REFUSED), step(LOAD, 0, 0, 0)];
    let after = |n: usize| (allowed.len() - n) as u8;
    steps.extend(allowed.iter().enumerate().map(|(n, call)| step(IS, after(n), 0, *call)));
    steps.extend([step(ANSWER, 0, 0, REFUSED), step(ANSWER, 0, 0, ALLOWED)]);
    let filter = Filter { count: steps.len() as u16, steps: steps.as_ptr() };
    let one: c_ulong = 1;
    // SAFETY: the filter and its steps live through the calls, laid out as
    // the kernel has them; it reads them and keeps nothing.
    unsafe {
        prctl(NO_NEW_PRIVILEGES, one, 0 as c_ulong, 0 as c_ulong, 0 as c_ulong) == 0
            && syscall(seccomp, FILTER, EVERY_THREAD, &raw const filter) == 0
    }
}

/// A phone's app does not shut itself off.
#[cfg(not(any(target_os = "macos", target_os = "linux")))]
pub fn close() -> bool {
    false
}
