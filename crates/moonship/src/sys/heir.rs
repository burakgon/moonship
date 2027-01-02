//! What a program leaves to be started as the system ends it for something it
//! did: by a signal, of which no panic tells. A library of the system that reads
//! what it may not, or gives up by itself, ends the program so. Nothing can be
//! asked for then, no memory and no lock, as whatever had it may have been cut
//! off in the middle: so all of it is ready before.

use super::{Pid, SIGABRT, pointers};
use std::ffi::{CString, c_char, c_int, c_short, c_void};
use std::io;
use std::path::Path;
use std::ptr;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};

/// An instruction that is none, a trap, `abort`, a number that cannot be, and
/// two of memory that is not there.
const FALLS: [c_int; 6] = [4, 5, SIGABRT, 8, if cfg!(target_os = "macos") { 10 } else { 7 }, 11];
/// On the stack that a thread has for this, where its own is used up.
const SA_ONSTACK: c_int = if cfg!(target_os = "macos") { 1 } else { 0x0800_0000 };
/// In a group of its own, which who began this program does not end with it, and
/// with no signal held back.
const POSIX_SPAWN_SETPGROUP: c_short = 0x2;
const POSIX_SPAWN_SETSIGMASK: c_short = 0x8;

/// Who hears a signal (`struct sigaction`).
#[repr(C)]
#[derive(Clone, Copy)]
struct Hears {
    handler: usize,
    #[cfg(target_os = "macos")]
    mask: u32,
    #[cfg(target_os = "linux")]
    mask: [u64; 16],
    flags: c_int,
    #[cfg(target_os = "linux")]
    restorer: usize,
}

unsafe extern "C" {
    static environ: *const *const c_char;
    fn sigaction(signal: c_int, new: *const Hears, old: *mut Hears) -> c_int;
    fn raise(signal: c_int) -> c_int;
    fn posix_spawnattr_init(attributes: *mut *mut c_void) -> c_int;
    fn posix_spawnattr_setflags(attributes: *mut *mut c_void, flags: c_short) -> c_int;
    fn posix_spawn(pid: *mut Pid, path: *const c_char, actions: *const c_void, attributes: *const *mut c_void, argv: *const *const c_char, envp: *const *const c_char) -> c_int;
}

struct Heir {
    path: CString,
    /// Its words, and where each is: where `front` is so, and where not.
    words: [(Vec<CString>, Vec<*const c_char>); 2],
    front: &'static AtomicBool,
    /// Linux has all of them in here, a Mac where the first says.
    attributes: [*mut c_void; 64],
    /// Who heard each of [`FALLS`] before: Rust tells of a stack that is used up.
    before: [Hears; FALLS.len()],
}

// SAFETY: what the pointers lead to is this one's own, and nobody changes it.
unsafe impl Send for Heir {}
unsafe impl Sync for Heir {}

static HEIR: OnceLock<Heir> = OnceLock::new();
/// Whether it is still to be started.
static OWED: AtomicBool = AtomicBool::new(false);

/// From now on `program` is started as the system ends this one, once: with the
/// first of `words` where `front` says so then, else with the second. Only the
/// first call counts.
pub fn leaves(program: &Path, words: [Vec<CString>; 2], front: &'static AtomicBool) -> io::Result<()> {
    use std::os::unix::ffi::OsStrExt as _;
    let path = CString::new(program.as_os_str().as_bytes())?;
    let mut attributes = [ptr::null_mut(); 64];
    // SAFETY: there is room for all that either system has in there, and it is
    // made before it is changed.
    let refused = unsafe {
        match posix_spawnattr_init(attributes.as_mut_ptr()) {
            0 => posix_spawnattr_setflags(attributes.as_mut_ptr(), POSIX_SPAWN_SETPGROUP | POSIX_SPAWN_SETSIGMASK),
            refused => refused,
        }
    };
    if refused != 0 {
        return Err(io::Error::from_raw_os_error(refused));
    }
    // SAFETY: each is one of numbers, for which nought is a value.
    let mut before: [Hears; FALLS.len()] = unsafe { std::mem::zeroed() };
    for (signal, before) in FALLS.iter().zip(&mut before) {
        // SAFETY: it is only asked who hears this one.
        super::check(unsafe { sigaction(*signal, ptr::null(), before) })?;
    }
    let words = words.map(|words| {
        let all: Vec<CString> = [path.clone()].into_iter().chain(words).collect();
        let at = pointers(&all);
        (all, at)
    });
    if HEIR.set(Heir { path, words, front, attributes, before }).is_err() {
        return Ok(());
    }
    OWED.store(true, Ordering::Release);
    // SAFETY: as above.
    let new = Hears { handler: fell as extern "C" fn(c_int) as usize, flags: SA_ONSTACK, ..unsafe { std::mem::zeroed() } };
    for signal in FALLS {
        // SAFETY: `fell` does only what one that hears a signal may.
        super::check(unsafe { sigaction(signal, &new, ptr::null_mut()) })?;
    }
    Ok(())
}

/// Nobody is started any more: what ends this program now does no more than that.
pub fn leaves_nobody() {
    if OWED.swap(false, Ordering::AcqRel)
        && let Some(heir) = HEIR.get()
    {
        heir.unheard();
    }
}

impl Heir {
    /// Each is heard as it was before.
    fn unheard(&self) {
        for (signal, before) in FALLS.iter().zip(&self.before) {
            // SAFETY: the system said it so itself.
            unsafe { sigaction(*signal, before, ptr::null_mut()) };
        }
    }
}

/// The program does once more what it was ended for as this returns, and is ended
/// as ever then: with the system's own report, which says where that was.
extern "C" fn fell(signal: c_int) {
    let Some(heir) = HEIR.get() else { return };
    heir.unheard();
    if OWED.swap(false, Ordering::AcqRel) {
        let (_, words) = &heir.words[usize::from(!heir.front.load(Ordering::Relaxed))];
        // SAFETY: on both systems this asks for no lock and no memory of this
        // program's, and all that it is given was made before and stays.
        unsafe { posix_spawn(ptr::null_mut(), heir.path.as_ptr(), ptr::null(), heir.attributes.as_ptr(), words.as_ptr(), environ) };
    }
    // That one is asked for, and it may be another program that does.
    if signal == SIGABRT {
        // SAFETY: it waits until this returns.
        unsafe { raise(signal) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::process::ExitStatusExt as _;

    const NAME: &str = "sys::heir::tests::what_the_system_ends_leaves_one_that_is_started";
    const CHILD: &str = "MOONSHIP_TEST_HEIR";

    /// What a program does in which a library of the system fails.
    fn falls(how: &str) {
        match how {
            // SAFETY: it is there to be ended by it.
            "reads what is not there" => unsafe { ptr::without_provenance_mut::<u8>(8).write_volatile(1) },
            "gives up" => std::process::abort(),
            "is told to" => {
                std::process::Command::new("kill").args(["-ABRT", &std::process::id().to_string()]).status().unwrap();
                std::thread::sleep(crate::patience::PATIENCE);
            }
            "has no stack left" => {
                fn deeper(n: u64) -> u64 {
                    let held = std::hint::black_box([n; 128]);
                    if n == u64::MAX { 0 } else { deeper(n + 1) + held[7] }
                }
                std::thread::spawn(|| deeper(0)).join().unwrap();
            }
            "is over in order" => {
                leaves_nobody();
                std::process::abort();
            }
            _ => unreachable!("{how}"),
        }
    }

    #[test]
    fn what_the_system_ends_leaves_one_that_is_started() {
        static FRONT: AtomicBool = AtomicBool::new(false);
        if let Ok(told) = std::env::var(CHILD) {
            let (how, to) = told.split_once('|').unwrap();
            FRONT.store(how == "gives up", Ordering::Relaxed);
            let says = |word: &str| ["-c", r#"echo "$1, group $(ps -o pgid= -p $$ | tr -d ' ') of $$" >> "$0""#, to, word].map(|word| CString::new(word).unwrap()).to_vec();
            leaves(Path::new("/bin/sh"), [says("in front"), says("behind")], &FRONT).unwrap();
            return falls(how);
        }
        crate::alone::alone(|dir| {
            for (how, signals, says) in [
                ("reads what is not there", &[11, 10, 7][..], Some("behind")),
                ("gives up", &[SIGABRT], Some("in front")),
                ("is told to", &[SIGABRT], Some("behind")),
                ("has no stack left", &[SIGABRT, 11, 10, 7], Some("behind")),
                ("is over in order", &[SIGABRT], None),
            ] {
                let to = dir.join(how);
                let out = std::process::Command::new(std::env::current_exe().unwrap()).args(["--exact", NAME, "--nocapture"]).env(CHILD, format!("{how}|{}", to.display())).output().unwrap();
                assert!(out.status.signal().is_some_and(|by| signals.contains(&by)), "{how}: {out:?}");
                let said = || std::fs::read_to_string(&to).unwrap_or_default();
                let Some(says) = says else {
                    std::thread::sleep(std::time::Duration::from_millis(300));
                    assert_eq!(said(), "", "{how}");
                    continue;
                };
                assert!(crate::patience::comes(|| said().ends_with('\n')), "{how}: {out:?}");
                let said = said();
                let own = said.trim().rsplit(' ').next().unwrap();
                assert_eq!(said, format!("{says}, group {own} of {own}\n"), "{how}");
            }
        });
    }
}
