//! The Unix calls that Rust's standard library does not offer,
//! declared by hand instead of through the `libc` crate (see
//! docs/dependencies.md). Platform layouts and constants live beside the
//! kernel event adapters for Darwin and Linux.
#![allow(unsafe_code)]

use std::ffi::{CStr, CString, OsStr, c_char, c_int, c_uint, c_ulong, c_void};
use std::fs::{File, OpenOptions};
use std::io;
use std::net::TcpStream;
use std::os::fd::{AsRawFd, FromRawFd, IntoRawFd, OwnedFd, RawFd};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::OpenOptionsExt;
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::ptr;
use std::sync::atomic::{AtomicI32, AtomicU64, Ordering};
use std::time::Duration;

#[cfg(target_os = "macos")]
#[path = "sys/darwin.rs"]
mod os;
#[cfg(target_os = "linux")]
#[path = "sys/linux.rs"]
mod os;
pub use os::*;
#[path = "sys/document.rs"]
pub mod document;
#[path = "sys/heir.rs"]
mod heir;
pub use heir::{leaves, leaves_nobody};
#[cfg(any(target_os = "linux", test))]
#[path = "sys/sha256.rs"]
mod sha256;
#[cfg(target_os = "linux")]
pub use sha256::sha256;
use os::{AF_INET6, IPV6_V6ONLY, MAP_ANON, NSIG, O_NOCTTY, O_NONBLOCK, SIG_SETMASK, TIOCGWINSZ, TIOCSCTTY, TIOCSWINSZ, Termios};

pub type Pid = i32;

/// Among how many programs one is looked for.
const AMONG: usize = 32;

/// What stands in a room of this program's own file that is filled in after it
/// was compiled. The compiler saw it empty, and may not answer from that.
pub fn written_later<const N: usize>(room: &'static [u8; N]) -> [u8; N] {
    // SAFETY: `room` is a whole array of this program.
    unsafe { std::ptr::read_volatile(room) }
}

/// Takes `names` out of this process's environment, and so out of what is
/// started from it.
pub fn without(names: &[&str]) {
    for name in names {
        // SAFETY: called only by main, before any thread or Bridge.
        unsafe { std::env::remove_var(name) };
    }
}

/// The first that `is` holds of among process `front`, those it started and
/// those they did: itself, or one it waits for.
pub fn nearest(front: Pid, is: impl Fn(Pid) -> bool) -> Option<Pid> {
    let mut all = vec![front];
    for at in 0..AMONG {
        let pid = *all.get(at)?;
        if is(pid) {
            return Some(pid);
        }
        all.extend(children(pid).into_iter().filter(|child| !all.contains(child)).collect::<Vec<_>>());
    }
    None
}

// Leading fields shared by Darwin and Linux. The rest of each linked
// entry belongs to getifaddrs and is never read or copied.
#[repr(C)]
struct Interface {
    next: *const Interface,
    name: *const c_char,
    flags: c_uint,
    address: *const u8,
}

/// `struct winsize`: a terminal's size in cells and pixels.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct Winsize {
    pub ws_row: u16,
    pub ws_col: u16,
    pub ws_xpixel: u16,
    pub ws_ypixel: u16,
}

/// `struct kevent`. `udata` is a `void *` in C; Moonship never stores a
/// pointer there.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct Kevent {
    pub ident: usize,
    pub filter: i16,
    pub flags: u16,
    pub fflags: u32,
    pub data: isize,
    pub udata: usize,
}

pub const EVFILT_READ: i16 = -1;
pub const EVFILT_WRITE: i16 = -2;
pub const EVFILT_PROC: i16 = -5;
pub const EVFILT_SIGNAL: i16 = -6;
pub const EVFILT_TIMER: i16 = -7;
pub const EVFILT_VNODE: i16 = -4;
pub const EV_ADD: u16 = 0x1;
pub const EV_DELETE: u16 = 0x2;
pub const EV_ONESHOT: u16 = 0x10;
pub const EV_CLEAR: u16 = 0x20;
pub const NOTE_DELETE: u32 = 0x1;
pub const NOTE_WRITE: u32 = 0x2;
pub const NOTE_EXTEND: u32 = 0x4;
pub const NOTE_ATTRIB: u32 = 0x8;
pub const NOTE_LINK: u32 = 0x10;
pub const NOTE_RENAME: u32 = 0x20;
pub const NOTE_REVOKE: u32 = 0x40;
pub const NOTE_EXIT: u32 = 0x8000_0000;
pub const NOTE_EXITSTATUS: u32 = 0x0400_0000;

pub const ESRCH: c_int = 3;
/// The computer, or this process, has as many files open as it may.
pub const ENFILE: c_int = 23;
pub const EMFILE: c_int = 24;
/// No Terminal is left to open, as a Mac says it and as Linux does.
pub const ENXIO: c_int = 6;
pub const ENOSPC: c_int = 28;
/// And no room for another process.
pub const EAGAIN: c_int = if cfg!(target_os = "macos") { 35 } else { 11 };
pub const ENOMEM: c_int = 12;
/// And no memory for what goes through a socket.
const ENOBUFS: c_int = if cfg!(target_os = "macos") { 55 } else { 105 };
pub const SIGHUP: c_int = 1;
pub const SIGABRT: c_int = 6;
pub const SIGKILL: c_int = 9;
pub const SIGTERM: c_int = 15;
pub const SIGWINCH: c_int = 28;

const O_RDWR: c_int = 0x2;
const F_GETFD: c_int = 1;
const F_SETFD: c_int = 2;
const F_GETFL: c_int = 3;
const F_SETFL: c_int = 4;
const FD_CLOEXEC: c_int = 1;
const TCSADRAIN: c_int = 1;
const SIG_DFL: usize = 0;
const LOCK_SH: c_int = 1;
const LOCK_EX: c_int = 2;
const LOCK_NB: c_int = 4;

unsafe extern "C" {
    fn getsockopt(fd: c_int, level: c_int, name: c_int, value: *mut c_void, len: *mut c_uint) -> c_int;
    fn setsockopt(fd: c_int, level: c_int, name: c_int, value: *const c_void, len: c_uint) -> c_int;
    fn socket(domain: c_int, kind: c_int, protocol: c_int) -> c_int;
    fn bind(fd: c_int, address: *const c_void, len: c_uint) -> c_int;
    fn posix_openpt(oflag: c_int) -> c_int;
    fn grantpt(fd: c_int) -> c_int;
    fn unlockpt(fd: c_int) -> c_int;
    fn ptsname_r(fd: c_int, buf: *mut c_char, buflen: usize) -> c_int;
    // `ioctl` and `fcntl` are variadic, and Apple's arm64 ABI passes variadic
    // arguments differently from fixed ones, so they must be declared so.
    fn ioctl(fd: c_int, request: c_ulong, ...) -> c_int;
    fn fcntl(fd: c_int, cmd: c_int, ...) -> c_int;
    fn fork() -> Pid;
    fn close(fd: c_int) -> c_int;
    fn setsid() -> Pid;
    fn dup2(from: c_int, to: c_int) -> c_int;
    fn chdir(path: *const c_char) -> c_int;
    fn execve(path: *const c_char, argv: *const *const c_char, envp: *const *const c_char) -> c_int;
    fn write(fd: c_int, buf: *const c_void, len: usize) -> isize;
    fn _exit(status: c_int) -> !;
    fn signal(sig: c_int, handler: usize) -> usize;
    fn sigprocmask(how: c_int, set: *const u32, old: *mut u32) -> c_int;
    fn waitpid(pid: Pid, status: *mut c_int, options: c_int) -> Pid;
    fn waitid(idtype: c_int, id: u32, info: *mut c_void, options: c_int) -> c_int;
    fn pthread_sigmask(how: c_int, set: *const u32, old: *mut u32) -> c_int;
    fn kill(pid: Pid, sig: c_int) -> c_int;
    fn flock(fd: c_int, operation: c_int) -> c_int;
    fn tcgetattr(fd: c_int, termios: *mut Termios) -> c_int;
    fn tcgetpgrp(fd: c_int) -> Pid;
    fn tcsetpgrp(fd: c_int, group: Pid) -> c_int;
    fn getpgrp() -> Pid;
    fn getpid() -> Pid;
    fn getsid(pid: Pid) -> Pid;
    #[link_name = "getpgid"]
    fn group_id(pid: Pid) -> Pid;
    fn tcsetattr(fd: c_int, action: c_int, termios: *const Termios) -> c_int;
    fn cfmakeraw(termios: *mut Termios);
    fn getentropy(buffer: *mut c_void, size: usize) -> c_int;
    fn getuid() -> u32;
    fn getifaddrs(first: *mut *mut Interface) -> c_int;
    fn freeifaddrs(first: *mut Interface);
    fn gethostname(name: *mut c_char, len: usize) -> c_int;
    fn access(path: *const c_char, mode: c_int) -> c_int;
    fn mmap(addr: *mut c_void, len: usize, prot: c_int, flags: c_int, fd: c_int, offset: i64) -> *mut c_void;
    fn munmap(addr: *mut c_void, len: usize) -> c_int;
    fn statvfs(path: *const c_char, buf: *mut u64) -> c_int;
    fn setpriority(which: c_int, who: u32, priority: c_int) -> c_int;
    fn getrlimit(what: c_int, files: *mut Files) -> c_int;
    fn setrlimit(what: c_int, files: *const Files) -> c_int;
}

/// What the kernel tells of a process: its name, its parent, the process
/// group in the foreground of its controlling terminal (0 if it has none),
/// and when it started, in microseconds since 1970, which tells it from
/// any later process given its number.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Process {
    pub name: String,
    pub parent: Pid,
    pub foreground: Pid,
    pub started: u64,
    /// Its controlling terminal's device, if it has one.
    pub tty: Option<u64>,
    /// Its own process group.
    pub group: Pid,
    /// Whether the kernel holds it stopped, as Ctrl-Z stops a job.
    pub stopped: bool,
}

/// What a standard stream of a process goes to: how somebody speaks with it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stream {
    Terminal,
    /// A pipe or a socket, with a program at its other end.
    Program,
    /// A file, or nothing.
    Other,
}

/// The job shell `shell` holds stopped, as Ctrl-Z leaves one, by the pid of
/// the process that leads it: one the shell started, in a group of its own
/// named by that pid, as the terminal's front was while it ran there. The
/// latest started where the shell holds more than one.
pub fn stopped_job(shell: Pid) -> Option<Pid> {
    let jobs = children(shell).into_iter().filter_map(|pid| Some((pid, process(pid)?)));
    jobs.filter(|(pid, job)| job.stopped && job.group == *pid && job.parent == shell).max_by_key(|(_, job)| job.started).map(|(pid, _)| pid)
}

/// Whether shell `shell` holds job `job` stopped, as `stopped_job` tells one.
pub fn holds_stopped(shell: Pid, job: Pid) -> bool {
    process(job).is_some_and(|process| process.stopped && process.group == job && process.parent == shell)
}

/// The process group in front of the terminal of `program`, a Terminal's
/// own program, as `tcgetpgrp` on its pty tells it: the kernel's own
/// record of that terminal, read now. None where it has no terminal.
pub fn front_group(program: Pid) -> Option<Pid> {
    process(program).filter(|program| program.tty.is_some() && program.foreground > 0).map(|program| program.foreground)
}

/// The job shell `shell` gave its terminal to since it was seen to have it
/// itself. One it held stopped is told neither by that look nor by the next,
/// for a stopped one, where `fg` comes between them: a shell gives the job
/// the terminal first and only then lets it go on, so it is in front by now.
pub fn given_since(shell: Pid) -> Option<Pid> {
    front_group(shell).filter(|&front| front != shell)
}

/// Whether process `pid` is in group `group`.
pub fn in_group(pid: Pid, group: Pid) -> bool {
    process(pid).is_some_and(|process| process.group > 0 && process.group == group)
}

/// How many files a process may have open: as it is now, which it may raise by
/// itself as far as the second (`struct rlimit`).
#[repr(C)]
struct Files {
    now: u64,
    most: u64,
}

/// RLIMIT_NOFILE.
const FILES: c_int = if cfg!(target_os = "macos") { 8 } else { 7 };

/// How many one of Moonship's has: what a Mac takes at the most of a program
/// that asks for a number (OPEN_MAX).
const MANY: u64 = 10240;

/// How many this process was begun with, where it has more by now: the first of
/// them, where that one began another that has as many from the start.
static GIVEN: AtomicU64 = AtomicU64::new(0);

/// What says it from one of those to the next.
const GIVEN_VAR: &str = "MOONSHIP_FILES";

/// Lets this process have more files open than it was begun with. A Mac gives
/// 256 to what an app or launchd begins, and each Terminal takes one of the
/// Keeper's, and each window, pane, phone and agent that is connected one of the
/// Core's, for as long as it is there. Called only by main; `tells` what it begins
/// or becomes by a variable, which only one may do beside which nothing runs yet.
pub fn more_files(tells: bool) {
    let mut files = Files { now: 0, most: 0 };
    // SAFETY: one whole `struct rlimit`, of two numbers of 64 bits on both
    // systems, which the first writes and the second reads.
    unsafe {
        if getrlimit(FILES, &mut files) != 0 {
            return;
        }
        let many = MANY.min(files.most);
        let given = if files.now < many {
            let given = std::mem::replace(&mut files.now, many);
            if setrlimit(FILES, &files) != 0 {
                return;
            }
            if tells {
                std::env::set_var(GIVEN_VAR, given.to_string());
            }
            given
        } else {
            std::env::var(GIVEN_VAR).ok().and_then(|given| given.parse().ok()).unwrap_or(0)
        };
        GIVEN.store(given, Ordering::Relaxed);
    }
}

/// Gives what this process is about to become as many as it was begun with
/// itself: what a person starts in a Terminal has as many as in any other.
/// Async-signal-safe, for the child of a fork.
fn as_many_files_as_before() {
    let given = GIVEN.load(Ordering::Relaxed);
    let mut files = Files { now: 0, most: 0 };
    // SAFETY: as in `more_files`.
    unsafe {
        if given > 0 && getrlimit(FILES, &mut files) == 0 {
            files.now = given.min(files.most);
            setrlimit(FILES, &files);
        }
    }
}

/// The session process `pid` is in: the pid of the one that began it.
pub fn session(pid: Pid) -> Option<Pid> {
    // SAFETY: getsid takes no pointer.
    let sid = unsafe { getsid(pid) };
    (sid > 0).then_some(sid)
}

/// The process group process `pid` is in.
pub fn group_of(pid: Pid) -> Option<Pid> {
    // SAFETY: getpgid takes no pointer.
    let group = unsafe { group_id(pid) };
    (pid > 0 && group > 0).then_some(group)
}

/// Fills `bytes` from the kernel's random source, at most 256 of them.
pub fn random(bytes: &mut [u8]) -> io::Result<()> {
    // SAFETY: the buffer holds as many bytes as it is said to.
    check(unsafe { getentropy(bytes.as_mut_ptr().cast(), bytes.len()) }).map(drop)
}

/// The process's memory: a block of at least [`BIG`] bytes comes straight
/// from the kernel and goes straight back when freed, the rest from malloc.
/// macOS's malloc keeps the blocks freed, and the pages under them as the
/// process's memory, as much as was ever in use at once: measured on macOS
/// 27.2, two blocks of 2 MB freed together left 4 MB behind for good. A
/// checkpoint of a long history, written and sent, would leave as much.
pub struct Memory;

/// The size from which a block comes from the kernel: far more than a
/// round of output, as much as a long history's snapshot.
pub const BIG: usize = 1 << 20;

/// What the kernel's pages are aligned to, at the least.
const PAGE: usize = 4096;

const PROT_READ: c_int = 0x01;
const PROT_WRITE: c_int = 0x02;
const MAP_PRIVATE: c_int = 0x0002;

fn big(layout: std::alloc::Layout) -> bool {
    layout.size() >= BIG && layout.align() <= PAGE
}

// SAFETY: every block is either malloc's or the kernel's, as its layout
// says, and freed by the same; the kernel's pages are aligned to more than
// any layout that goes to it asks.
unsafe impl std::alloc::GlobalAlloc for Memory {
    unsafe fn alloc(&self, layout: std::alloc::Layout) -> *mut u8 {
        if !big(layout) {
            // SAFETY: the caller's layout, as given.
            return unsafe { std::alloc::System.alloc(layout) };
        }
        // SAFETY: new private pages, at no address asked for.
        let block = unsafe { mmap(ptr::null_mut(), layout.size(), PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANON, -1, 0) };
        if block as usize == usize::MAX { ptr::null_mut() } else { block.cast() }
    }

    unsafe fn alloc_zeroed(&self, layout: std::alloc::Layout) -> *mut u8 {
        if !big(layout) {
            // SAFETY: the caller's layout, as given.
            return unsafe { std::alloc::System.alloc_zeroed(layout) };
        }
        // SAFETY: as `alloc`; new pages are zeroed.
        unsafe { self.alloc(layout) }
    }

    unsafe fn dealloc(&self, block: *mut u8, layout: std::alloc::Layout) {
        if !big(layout) {
            // SAFETY: malloc's block, with the layout it was given.
            return unsafe { std::alloc::System.dealloc(block, layout) };
        }
        // SAFETY: the kernel's pages, as many as were mapped.
        unsafe { munmap(block.cast(), layout.size()) };
    }

    unsafe fn realloc(&self, block: *mut u8, layout: std::alloc::Layout, size: usize) -> *mut u8 {
        // SAFETY: the caller's alignment, which `layout` already passed.
        let new = unsafe { std::alloc::Layout::from_size_align_unchecked(size, layout.align()) };
        if !big(layout) && !big(new) {
            // SAFETY: malloc's block, with the layout it was given.
            return unsafe { std::alloc::System.realloc(block, layout, size) };
        }
        // SAFETY: a new block, the old one's bytes copied as far as both
        // hold them, then the old one freed as it was made.
        unsafe {
            let moved = self.alloc(new);
            if !moved.is_null() {
                ptr::copy_nonoverlapping(block, moved, layout.size().min(size));
                self.dealloc(block, layout);
            }
            moved
        }
    }
}

/// Only addresses already assigned here. Never sends a packet.
pub fn local_addresses() -> Vec<(String, std::net::IpAddr)> {
    use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
    let mut first = ptr::null_mut();
    // SAFETY: first is a valid out pointer. On success getifaddrs owns
    // the list and all its strings and addresses until freeifaddrs.
    if unsafe { getifaddrs(&mut first) } != 0 || first.is_null() {
        return Vec::new();
    }
    let mut interfaces = Vec::new();
    let mut cursor = first.cast_const();
    // SAFETY: traverse only next pointers supplied by getifaddrs and
    // copy the name and address before freeing the list. Both platforms
    // use a 16-byte sockaddr_in with four address bytes at offset 4,
    // and a 28-byte sockaddr_in6 with sixteen address bytes at offset 8.
    unsafe {
        while let Some(item) = cursor.as_ref() {
            cursor = item.next;
            let address = item.address;
            if item.flags & 1 == 0
                || item.flags & 8 != 0
                || address.is_null()
                || item.name.is_null()
            {
                continue;
            }
            #[cfg(target_os = "macos")]
            let (family, length, inet6) = (*address.add(1) as u16, *address, 30);
            #[cfg(target_os = "linux")]
            let (family, length, inet6) = (address.cast::<u16>().read_unaligned(), u8::MAX, 10);
            let ip = if family == 2 && length >= 16 {
                IpAddr::V4(Ipv4Addr::from(address.add(4).cast::<[u8; 4]>().read()))
            } else if family == inet6 && length >= 28 {
                IpAddr::V6(Ipv6Addr::from(address.add(8).cast::<[u8; 16]>().read()))
            } else {
                continue;
            };
            let name = CStr::from_ptr(item.name).to_string_lossy().into_owned();
            interfaces.push((name, ip));
        }
        freeifaddrs(first);
    }
    interfaces
}

pub fn host_name() -> Option<String> {
    let mut name = [0u8; 256];
    // SAFETY: gethostname may write at most the length supplied.
    if unsafe { gethostname(name.as_mut_ptr().cast(), name.len()) } != 0 {
        return None;
    }
    let end = name.iter().position(|&c| c == 0)?;
    std::str::from_utf8(&name[..end]).ok().map(str::to_owned)
}

/// The arguments in what a Mac's kernel gives of a process (KERN_PROCARGS2),
/// and where the environment begins: it is the count of arguments, the
/// program's path and the NULs that fill it up, the arguments, then the
/// variables.
#[cfg(any(target_os = "macos", test))]
fn arguments_in(raw: &[u8]) -> Option<(Vec<&[u8]>, &[u8])> {
    let count = i32::from_ne_bytes(raw.get(..4)?.try_into().ok()?);
    let path = raw.get(4..)?;
    let path = &path[path.iter().position(|&b| b == 0)?..];
    let mut rest = &path[path.iter().position(|&b| b != 0)?..];
    let mut arguments = Vec::new();
    for _ in 0..count {
        let end = rest.iter().position(|&b| b == 0)?;
        arguments.push(&rest[..end]);
        rest = &rest[end + 1..];
    }
    // One that named itself anew, as Pi does, has that name alone, and NULs
    // in the place of all the others.
    if arguments.len() > 1 && arguments[1..].iter().all(|argument| argument.is_empty()) {
        rest = &rest[rest.iter().position(|&b| b != 0).unwrap_or(rest.len())..];
    }
    Some((arguments, rest))
}

/// The value of variable `name` in an environment as the kernel keeps it:
/// `NAME=VALUE`, each ended by a NUL.
fn variable_in(environment: &[u8], name: &str) -> Option<Vec<u8>> {
    let mut variables = environment.split(|&b| b == 0).take_while(|v| !v.is_empty());
    variables.find_map(|v| v.strip_prefix(name.as_bytes())?.strip_prefix(b"=")).map(<[u8]>::to_vec)
}

/// All of them, the first of a name as [`variable_in`] finds it.
fn variables_in(environment: &[u8]) -> std::collections::BTreeMap<String, std::ffi::OsString> {
    use std::os::unix::ffi::OsStringExt;
    let mut all = std::collections::BTreeMap::new();
    for variable in environment.split(|&b| b == 0).take_while(|v| !v.is_empty()) {
        let Some(at) = variable.iter().position(|&b| b == b'=') else { continue };
        if let Ok(name) = std::str::from_utf8(&variable[..at]) {
            all.entry(name.to_owned()).or_insert_with(|| std::ffi::OsString::from_vec(variable[at + 1..].to_vec()));
        }
    }
    all
}

/// The user this process runs as.
/// The bytes this user may still write on the disk that holds `path`.
pub fn free_bytes(path: &Path) -> io::Result<u64> {
    let path = CString::new(path.as_os_str().as_bytes())?;
    // Larger than `struct statvfs` on either system (64 bytes on macOS, 112
    // on Linux), and as aligned.
    let mut buf = [0u64; 32];
    // SAFETY: the path is NUL-terminated; statvfs writes one struct into
    // the buffer, which holds it.
    check(unsafe { statvfs(path.as_ptr(), buf.as_mut_ptr()) })?;
    // `f_frsize`, then `f_bavail`: after three blocks counts of 32 bits on
    // macOS, of 64 on Linux.
    let size = buf.get(1).copied().unwrap_or(0);
    let free = if cfg!(target_os = "macos") { buf.get(3).map_or(0, |pair| u64::from(pair.to_ne_bytes().first_chunk::<4>().map_or(0, |b| u32::from_ne_bytes(*b)))) } else { buf.get(4).copied().unwrap_or(0) };
    Ok(size.saturating_mul(free))
}

/// Whether something was not written because the disk, or this user's part of
/// it, is full.
pub fn is_full(e: &io::Error) -> bool {
    matches!(e.kind(), io::ErrorKind::StorageFull | io::ErrorKind::QuotaExceeded)
}

/// Whether the computer had no process, no memory or no file for one more, which
/// it may have in a moment.
pub fn short_of_room(e: &io::Error) -> bool {
    matches!(e.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::OutOfMemory) || [EMFILE, ENFILE, ENOBUFS].map(Some).contains(&e.raw_os_error())
}

/// Whether something on this computer has TCP port `port`, at any address
/// and of any account. The port is only bound here and let go again, never
/// listened on: nothing can connect to it meanwhile, and no firewall asks
/// the person about it. A family this computer does not have has no port.
pub fn port_taken(port: u16) -> bool {
    const AF_INET: c_int = 2;
    const SOCK_STREAM: c_int = 1;
    const IPPROTO_IPV6: c_int = 41;
    let taken = |family: c_int| {
        // SAFETY: no pointers. The new descriptor, if any, is owned below.
        let fd = unsafe { socket(family, SOCK_STREAM, 0) };
        if fd < 0 {
            return false;
        }
        // SAFETY: socket made this descriptor just now, for no one else.
        let fd = unsafe { OwnedFd::from_raw_fd(fd) };
        let _ = set_cloexec(fd.as_raw_fd(), true);
        // `sockaddr_in` is 16 bytes and `sockaddr_in6` 28; both begin with
        // the family and the port, and all zeros after them is any address.
        let mut address = [0u8; 28];
        let len = if family == AF_INET { 16 } else { 28 };
        address[..2].copy_from_slice(&os::address_family(family, len));
        address[2..4].copy_from_slice(&port.to_be_bytes());
        if family == AF_INET6 {
            // Else it stands for the other family's too, where that is free.
            let only: c_int = 1;
            // SAFETY: IPV6_V6ONLY takes a pointer to one integer.
            unsafe { setsockopt(fd.as_raw_fd(), IPPROTO_IPV6, IPV6_V6ONLY, (&raw const only).cast(), size_of::<c_int>() as c_uint) };
        }
        // SO_REUSEADDR stays off: with it a Mac binds every address of a
        // port that a server has at one of them.
        // SAFETY: `address` has at least `len` bytes of a complete address.
        let bound = check(unsafe { bind(fd.as_raw_fd(), address.as_ptr().cast(), len.into()) });
        bound.is_err_and(|e| e.kind() == io::ErrorKind::AddrInUse)
    };
    taken(AF_INET) || taken(AF_INET6)
}

pub fn uid() -> u32 {
    // SAFETY: getuid cannot fail.
    unsafe { getuid() }
}

/// The home folder of this account as the system keeps it, whatever HOME
/// says.
pub fn account_home() -> Option<std::path::PathBuf> {
    home_of(uid())
}

/// How much a socket between Moonship's processes holds each way: macOS
/// gives a Unix socket 8 KiB, which had a Terminal's output go from the
/// Keeper to the Core, and from the Core to the App, 8 KiB a wakeup of
/// each. Only what is in flight takes memory.
pub const SOCKET_BUFFER: c_int = 1 << 20;

/// Lets socket `fd` hold [`SOCKET_BUFFER`] bytes each way.
pub fn socket_buffers(fd: RawFd) -> io::Result<()> {
    set_socket_buffers(fd, SOCKET_BUFFER)
}

/// Keep a viewer near the current screen even when the far end is slow.
/// Watchers and the Keeper still use the full lossless buffer.
pub fn viewer_buffers(fd: RawFd) -> io::Result<()> {
    set_socket_buffers(fd, 48 << 10)
}

fn set_socket_buffers(fd: RawFd, budget: c_int) -> io::Result<()> {
    #[cfg(target_os = "macos")]
    let (level, send, receive) = (0xffff, 0x1001, 0x1002);
    #[cfg(target_os = "linux")]
    let (level, send, receive) = (1, 7, 8);
    for option in [send, receive] {
        // Linux doubles SO_SNDBUF and SO_RCVBUF internally. Keep the
        // actual buffering budget (and the lag before resync) the same.
        let size = if cfg!(target_os = "linux") {
            budget / 2
        } else {
            budget
        };
        // SAFETY: an int, by its address and size, which setsockopt reads.
        let set = unsafe { setsockopt(fd, level, option, (&raw const size).cast(), size_of::<c_int>() as c_uint) };
        if set != 0 {
            return Err(io::Error::last_os_error());
        }
    }
    Ok(())
}

/// Can this user execute the file? X_OK is 1 on both systems.
pub fn executable(path: &Path) -> bool {
    let Ok(name) = CString::new(path.as_os_str().as_bytes()) else { return false };
    // SAFETY: name is NUL-terminated and lives through the call.
    path.is_file() && unsafe { access(name.as_ptr(), 1) == 0 }
}

/// Can this user write to the file or folder? W_OK is 2 on both systems.
pub fn writable(path: &Path) -> bool {
    let Ok(name) = CString::new(path.as_os_str().as_bytes()) else { return false };
    // SAFETY: name is NUL-terminated and lives through the call.
    unsafe { access(name.as_ptr(), 2) == 0 }
}

/// File `path` opened to read where it is a regular file: a pipe, a socket
/// or a device in its place is never waited on, and is an error.
pub fn open_regular(path: &Path) -> io::Result<File> {
    let file = File::options().read(true).custom_flags(O_NONBLOCK | O_NOCTTY).open(path)?;
    if !file.metadata()?.is_file() {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "not a regular file"));
    }
    Ok(file)
}

/// A short configuration file on a lookup path. A FIFO in its place
/// must never hold up the Sidebar or the Core.
pub fn small_text(path: &Path, limit: u64) -> Option<String> {
    use std::io::Read;
    let file = File::options().read(true).custom_flags(O_NONBLOCK | O_NOCTTY).open(path).ok()?;
    let meta = file.metadata().ok()?;
    if !meta.is_file() || meta.len() > limit {
        return None;
    }
    let mut text = String::new();
    file.take(limit + 1).read_to_string(&mut text).ok()?;
    (text.len() as u64 <= limit).then_some(text)
}

/// Readline and ZLE read individual keys and draw them while retaining
/// signals. A raw program can share the shell's foreground group. Skip
/// redraws in raw mode, and check the group again on the actual PTY.
pub fn editing_line(fd: RawFd, shell: Pid) -> bool {
    let mut mode = Termios::default();
    // SAFETY: tcgetattr fills one termios. tcgetpgrp takes only the live fd.
    unsafe { tcgetattr(fd, &mut mode) == 0 && mode.edits_line() && tcgetpgrp(fd) == shell }
}

/// How the programs of terminal `fd` read it now: whether by whole lines,
/// and whether what is typed shows.
pub fn lines_and_echo(fd: RawFd) -> Option<(bool, bool)> {
    let mut mode = Termios::default();
    // SAFETY: tcgetattr fills one termios.
    (unsafe { tcgetattr(fd, &mut mode) } == 0).then(|| mode.lines_and_echo())
}

/// A terminal in raw mode: every byte typed reaches the program at once,
/// unechoed and uninterpreted. Dropping it restores the terminal.
#[derive(Debug)]
pub struct RawMode {
    fd: RawFd,
    saved: Termios,
}

impl RawMode {
    pub fn enter(fd: RawFd) -> io::Result<Self> {
        Self::set(fd, false)
    }

    /// A Helper edits its own draft and handles Ctrl-C, but keeps normal output.
    pub fn editor(fd: RawFd) -> io::Result<Self> {
        Self::set(fd, true)
    }

    fn set(fd: RawFd, editor: bool) -> io::Result<Self> {
        let mut saved = Termios::default();
        // SAFETY: tcgetattr fills the `struct termios` it is given.
        check(unsafe { tcgetattr(fd, &mut saved) })?;
        let mut raw = saved;
        // SAFETY: cfmakeraw only changes the flags of the struct it is given.
        unsafe { cfmakeraw(&mut raw) };
        if editor {
            raw.keep_editor_flags(&saved);
        }
        // SAFETY: tcsetattr reads one `struct termios`.
        check(unsafe { tcsetattr(fd, TCSADRAIN, &raw) })?;
        Ok(Self { fd, saved })
    }
}

impl Drop for RawMode {
    fn drop(&mut self) {
        // SAFETY: as in `enter`.
        unsafe { tcsetattr(self.fd, TCSADRAIN, &self.saved) };
    }
}

/// The size of the terminal `fd` is.
pub fn window_size(fd: RawFd) -> io::Result<Winsize> {
    let mut size = Winsize { ws_row: 0, ws_col: 0, ws_xpixel: 0, ws_ypixel: 0 };
    // SAFETY: TIOCGWINSZ fills one `struct winsize`.
    check(unsafe { ioctl(fd, TIOCGWINSZ, &mut size as *mut Winsize) })?;
    Ok(size)
}

fn check(ret: c_int) -> io::Result<c_int> {
    if ret == -1 { Err(io::Error::last_os_error()) } else { Ok(ret) }
}

/// How long each read and each write of a stream waits, or for as long as it
/// takes. Whoever sets that goes this way, as a Mac refuses it, EINVAL, of a
/// stream whose other end has gone: what was said last is still in it then, and
/// none of it may be lost for that. Nothing waits there any more.
pub trait Waits {
    fn reads_within(&self, most: Option<Duration>) -> io::Result<()>;
    fn writes_within(&self, most: Option<Duration>) -> io::Result<()>;
}

impl Waits for UnixStream {
    fn reads_within(&self, most: Option<Duration>) -> io::Result<()> {
        or_gone(self.set_read_timeout(most))
    }
    fn writes_within(&self, most: Option<Duration>) -> io::Result<()> {
        or_gone(self.set_write_timeout(most))
    }
}

impl Waits for TcpStream {
    fn reads_within(&self, most: Option<Duration>) -> io::Result<()> {
        or_gone(self.set_read_timeout(most))
    }
    fn writes_within(&self, most: Option<Duration>) -> io::Result<()> {
        or_gone(self.set_write_timeout(most))
    }
}

fn or_gone(set: io::Result<()>) -> io::Result<()> {
    const EINVAL: i32 = 22;
    set.or_else(|e| if e.raw_os_error() == Some(EINVAL) { Ok(()) } else { Err(e) })
}

/// Whether `fd` is closed when this process executes another program.
pub fn set_cloexec(fd: RawFd, on: bool) -> io::Result<()> {
    // SAFETY: F_GETFD and F_SETFD take no pointer; a bad fd is reported as EBADF.
    let flags = check(unsafe { fcntl(fd, F_GETFD) })?;
    let flags = if on { flags | FD_CLOEXEC } else { flags & !FD_CLOEXEC };
    check(unsafe { fcntl(fd, F_SETFD, flags) }).map(drop)
}

/// `struct pollfd`, the same on macOS and Linux.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct PollFd {
    pub fd: c_int,
    pub events: i16,
    pub revents: i16,
}

pub const POLLIN: i16 = 0x1;
pub const POLLOUT: i16 = 0x4;
const POLLERR: i16 = 0x8;
const POLLHUP: i16 = 0x10;

/// Waits until one of `fds` can be read or written, or its other end is
/// closed, for at most `timeout`; an interrupted wait finds none.
pub fn poll(fds: &mut [PollFd], timeout: Duration) -> io::Result<usize> {
    #[cfg(target_os = "macos")]
    type Count = c_uint;
    #[cfg(target_os = "linux")]
    type Count = c_ulong;
    unsafe extern "C" {
        #[link_name = "poll"]
        fn poll_fds(fds: *mut PollFd, count: Count, timeout: c_int) -> c_int;
    }
    // Rounded up, so that a wait never ends just before its time.
    let ms = timeout.as_nanos().div_ceil(1_000_000).min(c_int::MAX as u128) as c_int;
    let count = Count::try_from(fds.len()).map_err(|_| io::Error::from(io::ErrorKind::InvalidInput))?;
    // SAFETY: the kernel writes at most `count` entries, all within `fds`.
    match check(unsafe { poll_fds(fds.as_mut_ptr(), count, ms) }) {
        Ok(n) => Ok(n as usize),
        Err(e) if e.kind() == io::ErrorKind::Interrupted => Ok(0),
        Err(e) => Err(e),
    }
}

/// Whether nobody reads any more what is written to `fd`: a pipe or a socket
/// whose other end is closed.
pub fn unread(fd: RawFd) -> bool {
    // Asked for with whether it can be written, else macOS says nothing.
    let mut fds = [PollFd { fd, events: POLLOUT, revents: 0 }];
    poll(&mut fds, Duration::ZERO).is_ok_and(|ready| ready > 0) && fds[0].revents & (POLLERR | POLLHUP) != 0
}

pub fn set_nonblocking(fd: RawFd) -> io::Result<()> {
    // SAFETY: as in `set_cloexec`.
    let flags = check(unsafe { fcntl(fd, F_GETFL) })?;
    check(unsafe { fcntl(fd, F_SETFL, flags | O_NONBLOCK) }).map(drop)
}

/// Takes an exclusive lock on `file`; `false` if another process holds it.
pub fn try_lock(file: &File) -> io::Result<bool> {
    // SAFETY: flock takes no pointer.
    match check(unsafe { flock(file.as_raw_fd(), LOCK_EX | LOCK_NB) }) {
        Ok(_) => Ok(true),
        Err(e) if e.kind() == io::ErrorKind::WouldBlock => Ok(false),
        Err(e) => Err(e),
    }
}

/// Whether another process holds the lock of `file` (`try_lock`): whoever
/// asks this at the same time is not taken for one. What the question takes
/// is let go as the file is closed.
pub fn locked(file: &File) -> bool {
    // SAFETY: flock takes no pointer.
    check(unsafe { flock(file.as_raw_fd(), LOCK_SH | LOCK_NB) }).is_err_and(|e| e.kind() == io::ErrorKind::WouldBlock)
}

/// For a test: has the system answer this thread as on a drive without locks,
/// ENOLCK to each that is asked for.
#[cfg(all(test, target_os = "linux"))]
pub fn has_no_locks() {
    refuses(if cfg!(target_arch = "x86_64") { 73 } else { 32 }, 37);
}

/// The same as on one that flushes nothing at a word, EINVAL to each `fsync`.
#[cfg(all(test, target_os = "linux"))]
pub fn flushes_nothing() {
    refuses(if cfg!(target_arch = "x86_64") { 74 } else { 82 }, 22);
}

/// The same as on one where no file has two names, EPERM to each second one.
#[cfg(all(test, target_os = "linux"))]
pub fn names_nothing_twice() {
    refuses(if cfg!(target_arch = "x86_64") { 265 } else { 37 }, 1);
}

#[cfg(all(test, target_os = "linux"))]
fn refuses(call: u32, why: u32) {
    #[repr(C)]
    struct Step(u16, u8, u8, u32);
    #[repr(C)]
    struct Steps(u16, *const Step);
    unsafe extern "C" {
        fn prctl(option: c_int, ...) -> c_int;
    }
    // By the number of the call: this one is refused, and any other is made.
    let steps = [Step(0x20, 0, 0, 0), Step(0x15, 0, 1, call), Step(0x06, 0, 0, 0x0005_0000 | why), Step(0x06, 0, 0, 0x7fff_0000)];
    let all = Steps(4, steps.as_ptr());
    // SAFETY: the steps are there until both calls are back. They hold for this
    // thread alone, PR_SET_NO_NEW_PRIVS and PR_SET_SECCOMP.
    let done = unsafe { [prctl(38, 1usize, 0usize, 0usize, 0usize), prctl(22, 2usize, &raw const all)] };
    assert_eq!(done, [0, 0], "{}", io::Error::last_os_error());
}

pub fn signal_process(pid: Pid, sig: c_int) -> io::Result<()> {
    // SAFETY: kill takes no pointer.
    check(unsafe { kill(pid, sig) }).map(drop)
}

/// The device of the terminal a pseudo-terminal's `master` drives: as
/// `process` tells a process's controlling terminal (`tdev` on Darwin,
/// `tty_nr` on Linux, the same number for a pts as `st_rdev`).
pub fn pty_device(master: RawFd) -> Option<u64> {
    use std::os::unix::fs::MetadataExt;
    let mut name = [0 as c_char; 128];
    // SAFETY: `name` has room for `name.len()` bytes, NUL included.
    if unsafe { ptsname_r(master, name.as_mut_ptr(), name.len()) } != 0 {
        return None;
    }
    // SAFETY: on success ptsname_r wrote a NUL-terminated string into `name`.
    let path = unsafe { CStr::from_ptr(name.as_ptr()) };
    let device = std::fs::metadata(Path::new(OsStr::from_bytes(path.to_bytes()))).ok()?.rdev();
    (device != 0).then_some(device)
}

/// The process groups of the session that `leader`, a Terminal's program,
/// began on the terminal `tty`: all it started that did not leave it.
/// Neither number tells that alone. A container counts its terminals from 0
/// again, and a person's programs in one are seen here on the number of a
/// Terminal's own; and once `leader` ended, its number can be given to
/// another, which may begin a session too. With its end the kernel takes the
/// terminal from what is left of its session, so none of that is told.
///
/// One pass over every process (`proc_listallpids` on Darwin, `/proc` on
/// Linux) asks each for its session, and those of this one for the rest.
/// This process is never among them, nor any group that holds a process
/// `spared` says is to be left alone.
pub fn session_groups(leader: Pid, tty: u64, spared: impl Fn(Pid) -> bool) -> Vec<Pid> {
    let me = std::process::id() as Pid;
    let (mut groups, mut kept): (Vec<Pid>, Vec<Pid>) = (Vec::new(), Vec::new());
    for pid in processes().into_iter().filter(|&pid| session(pid) == Some(leader)) {
        let Some(process) = process(pid).filter(|p| p.tty == Some(tty)) else { continue };
        if pid == me || spared(pid) {
            kept.push(process.group);
        } else if !groups.contains(&process.group) {
            groups.push(process.group);
        }
    }
    groups.retain(|group| !kept.contains(group) && *group > 1);
    groups
}

pub fn signal_group(group: Pid, sig: c_int) -> io::Result<()> {
    // SAFETY: kill takes no pointer. A negative pid names a process group.
    check(unsafe { kill(-group, sig) }).map(drop)
}

// A launcher or consultation runs one login probe or provider at a time
// in a separate group. A hangup from the Keeper must still reach that
// group when the Terminal is closed. Exec resets the caught signal.
static PROVIDER: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(0);

pub fn helper_hangup() {
    end_provider_on(&[SIGHUP]);
}

/// Unlike a Helper, a launcher has no editor to handle Control-C.
pub fn launcher_signals() {
    const SIGINT: c_int = 2;
    end_provider_on(&[SIGHUP, SIGINT, SIGTERM]);
}

fn end_provider_on(signals: &[c_int]) {
    extern "C" fn hangup(sig: c_int) {
        let group = PROVIDER.load(std::sync::atomic::Ordering::SeqCst);
        // SAFETY: kill and _exit are async-signal-safe. No locks, allocation
        // or Rust destructors run in this signal handler.
        unsafe {
            if group > 1 { kill(-group, SIGKILL); }
            _exit(if sig == SIGHUP { 1 } else { 128 + sig })
        }
    }
    for &sig in signals {
        // SAFETY: hangup has the required C signal handler signature.
        unsafe { signal(sig, hangup as *const () as usize); }
    }
}

/// Whether Control-C ends this program: not while it waits for a setup
/// it ran, which Control-C ends instead.
pub fn ignore_interrupt(ignore: bool) {
    const SIGINT: c_int = 2;
    const SIG_DFL: usize = 0;
    const SIG_IGN: usize = 1;
    // SAFETY: signal with SIG_DFL or SIG_IGN installs no handler of ours,
    // and is async-signal-safe, as a child's pre_exec needs.
    unsafe { signal(SIGINT, if ignore { SIG_IGN } else { SIG_DFL }) };
}

/// Lets Control-C end the program `command` starts, where the one that
/// starts it ignores Control-C itself.
pub fn interrupt_in_child(command: &mut std::process::Command) {
    use std::os::unix::process::CommandExt;
    // SAFETY: only `signal`, which is async-signal-safe, runs in the child
    // between fork and exec.
    unsafe {
        command.pre_exec(|| {
            ignore_interrupt(false);
            Ok(())
        });
    }
}

pub fn provider_group(group: Pid) {
    PROVIDER.store(group, std::sync::atomic::Ordering::SeqCst);
}

/// Waits for a child that is exiting or has exited, and returns its wait
/// status; `None` if it was collected already. Only for a child known to be
/// on its way out, which takes microseconds: a live one would block it
/// until it exits.
pub fn collect(pid: Pid) -> Option<c_int> {
    let mut status = 0;
    loop {
        // SAFETY: `status` is a valid place for waitpid to write.
        let r = unsafe { waitpid(pid, &mut status, 0) };
        if r == pid {
            return Some(status);
        }
        if r == -1 && io::Error::last_os_error().kind() == io::ErrorKind::Interrupted {
            continue;
        }
        return None;
    }
}

/// Whether child `pid` has ended, which collects it, or is no child of this
/// process: one that runs is not waited for.
pub fn collected(pid: Pid) -> bool {
    const WNOHANG: c_int = 1;
    let mut status = 0;
    // SAFETY: `status` is a valid place for waitpid to write.
    let r = unsafe { waitpid(pid, &mut status, WNOHANG) };
    r == pid || r == -1 && io::Error::last_os_error().kind() != io::ErrorKind::Interrupted
}

/// Closes every descriptor above 2 this process inherited, but those in
/// `keep`. A daemon must not hold its parent's files for the rest of its
/// life (a pipe kept open never reaches end of file), nor pass them on to
/// every program it starts. Call it first, before anything in this process
/// opens a file.
pub fn close_inherited(keep: &[RawFd]) -> io::Result<()> {
    let fds: Vec<RawFd> = std::fs::read_dir("/dev/fd")?
        .filter_map(|entry| entry.ok()?.file_name().to_str()?.parse().ok())
        .collect();
    for fd in fds.into_iter().filter(|fd| *fd > 2 && !keep.contains(fd)) {
        // SAFETY: nothing in this process refers to these descriptors: they
        // were open before it started. The directory read above has closed
        // its own descriptor already, so closing that number is a no-op.
        unsafe { close(fd) };
    }
    Ok(())
}

/// Takes ownership of a file descriptor this process inherited across a
/// Handoff, after making sure it is open.
///
/// It is marked close-on-exec again at once, so that no program started from
/// now on inherits it.
pub fn adopt(fd: RawFd) -> io::Result<OwnedFd> {
    // SAFETY: F_GETFD takes no pointer; it fails with EBADF if `fd` is closed.
    check(unsafe { fcntl(fd, F_GETFD) })?;
    set_cloexec(fd, true)?;
    // SAFETY: the previous version of this very process handed `fd` down
    // through exec and no longer exists, so nothing else owns it.
    Ok(unsafe { OwnedFd::from_raw_fd(fd) })
}

/// Replaces this process with `path`, keeping its pid, its children and
/// every descriptor not marked close-on-exec. Returns only if that failed,
/// with the reason, and then nothing has changed: unlike std's
/// `CommandExt::exec`, which first resets SIGPIPE to its default, after
/// which a daemon dies the next time it writes to a peer that has gone.
pub fn exec(path: &CStr, argv: &[CString], envp: &[CString]) -> io::Error {
    let (argv, envp) = (pointers(argv), pointers(envp));
    // SAFETY: every pointer is to a NUL-terminated string, both arrays end
    // with NULL, and all of it outlives the call.
    unsafe { execve(path.as_ptr(), argv.as_ptr(), envp.as_ptr()) };
    io::Error::last_os_error()
}

/// The array a system call takes for `words`, which are to outlive it.
fn pointers(words: &[CString]) -> Vec<*const c_char> {
    words.iter().map(|word| word.as_ptr()).chain([ptr::null()]).collect()
}

/// Starts a new session, so the process is no longer tied to the terminal of
/// whoever started it. Meant for `CommandExt::pre_exec`.
fn detach() -> io::Result<()> {
    // SAFETY: setsid takes no arguments and is async-signal-safe.
    check(unsafe { setsid() }).map(drop)
}

const SIGTTOU: c_int = 22;
const SIG_IGN: usize = 1;

/// Gives the terminal on `fd` to process group `group`, as a shell gives it
/// to the program it runs and takes it back: allowed from the background.
pub fn foreground(fd: RawFd, group: Pid) -> io::Result<()> {
    // SAFETY: signal and tcsetpgrp take no pointer; SIGTTOU is ignored only
    // while the terminal changes hands, then given back what it was.
    unsafe {
        let before = signal(SIGTTOU, SIG_IGN);
        let done = tcsetpgrp(fd, group);
        signal(SIGTTOU, before);
        check(done).map(drop)
    }
}

/// This process's own group.
pub fn own_group() -> Pid {
    // SAFETY: getpgrp takes nothing and cannot fail.
    unsafe { getpgrp() }
}

fn take_terminal() -> io::Result<()> {
    // SAFETY: async-signal-safe calls only: signal, getpid, tcsetpgrp.
    // The terminal by the first of input, output and errors that is one:
    // a program whose input is nothing writes to it all the same.
    unsafe {
        signal(SIGTTOU, SIG_IGN);
        let _ = tcsetpgrp(0, getpid()) == 0 || tcsetpgrp(1, getpid()) == 0 || tcsetpgrp(2, getpid()) == 0;
        signal(SIGTTOU, SIG_DFL);
    }
    Ok(())
}

/// Starts a program in a group of its own in the foreground of the
/// terminal this process has, as a shell starts one.
pub fn in_front(command: &mut std::process::Command) -> io::Result<std::process::Child> {
    use std::os::unix::process::CommandExt;
    command.process_group(0);
    // SAFETY: take_terminal only makes async-signal-safe calls.
    unsafe {
        command.pre_exec(take_terminal);
    }
    let child = command.spawn()?;
    let _ = foreground(0, child.id() as Pid);
    Ok(child)
}

// waitid(2): P_PID; WSTOPPED | WEXITED | WNOWAIT, and WSTOPPED | WNOHANG;
// CLD_STOPPED in si_code.
const P_PID: c_int = 1;
#[cfg(target_os = "macos")]
const STOPPED_OR_ENDED: c_int = 0x08 | 0x04 | 0x20;
#[cfg(target_os = "linux")]
const STOPPED_OR_ENDED: c_int = 0x02 | 0x04 | 0x0100_0000;
#[cfg(target_os = "macos")]
const STOPPED_NOW: c_int = 0x08 | 0x01;
#[cfg(target_os = "linux")]
const STOPPED_NOW: c_int = 0x02 | 0x01;
const CLD_STOPPED: c_int = 5;
#[cfg(target_os = "macos")]
const SIG_BLOCK: c_int = 1;
#[cfg(target_os = "linux")]
const SIG_BLOCK: c_int = 0;

/// Waits until child `pid` stops or ends: `true` once it is stopped, as
/// Ctrl-Z stops a program, that stop told no more. Its end is left for
/// its own wait to collect, and is `false`, as is a process that is no
/// child of this one's.
pub fn wait_stopped(pid: Pid) -> bool {
    // A siginfo_t, of 104 bytes on Darwin and 128 on Linux; si_code is its
    // third int on both.
    #[repr(C, align(8))]
    struct Info([c_int; 32]);
    loop {
        let mut info = Info([0; 32]);
        // SAFETY: the kernel writes one siginfo_t, which the buffer holds.
        let done = unsafe { waitid(P_PID, pid as u32, info.0.as_mut_ptr().cast(), STOPPED_OR_ENDED) };
        if done == 0 {
            let stopped = info.0[2] == CLD_STOPPED;
            if stopped {
                // Taken, so that the next wait is for the next stop, which
                // can never collect an end, as WEXITED is not asked.
                // SAFETY: as above.
                unsafe { waitid(P_PID, pid as u32, info.0.as_mut_ptr().cast(), STOPPED_NOW) };
            }
            return stopped;
        }
        if io::Error::last_os_error().kind() != io::ErrorKind::Interrupted {
            return false;
        }
    }
}

/// Brings process group `group` back to the front of the terminal on
/// `fd` and lets it go on, as a shell's `fg` does. For a thread of its
/// own: SIGTTOU stays held off in that thread from then on, as giving the
/// terminal away from the background needs, where `foreground` would
/// change what the whole process does with it under another thread.
pub fn bring_back(fd: RawFd, group: Pid) -> io::Result<()> {
    let mut held = [0u32; 32];
    held[0] = 1 << (SIGTTOU - 1);
    // SAFETY: the mask is a whole sigset_t of either system, and changes
    // this thread's alone; tcgetpgrp and tcsetpgrp take no pointer.
    unsafe {
        pthread_sigmask(SIG_BLOCK, held.as_ptr(), ptr::null_mut());
        if tcgetpgrp(fd) != group {
            let _ = tcsetpgrp(fd, group);
        }
    }
    signal_group(group, SIGCONT)
}

/// Starts the program `command` starts in a session of its own, with no
/// terminal: a shell there that wants one is not stopped for it, and its
/// group is all it starts.
pub fn own_session(command: &mut std::process::Command) {
    use std::os::unix::process::CommandExt;
    // SAFETY: detach only calls setsid, which is async-signal-safe.
    unsafe {
        command.pre_exec(detach);
    }
}

/// Give a background process its own session, even when launched in a
/// multithreaded App. Keep only async-signal-safe work in pre_exec.
pub fn detached(command: &mut std::process::Command) -> io::Result<std::process::Child> {
    use std::os::unix::process::CommandExt;
    #[cfg(target_os = "linux")]
    restore_desktop_env(command);
    // SAFETY: setsid, getrlimit and setrlimit are async-signal-safe.
    unsafe {
        command.pre_exec(|| {
            as_many_files_as_before();
            detach()
        });
    }
    command.spawn()
}

/// What this process prints goes nowhere from here on: whoever reads it hears
/// that it ended.
pub fn print_nowhere() -> io::Result<()> {
    let nowhere = File::options().write(true).open("/dev/null")?;
    // SAFETY: both files are open, and dup2 closes the second by itself.
    check(unsafe { dup2(nowhere.as_raw_fd(), 1) }).map(drop)
}

/// Has this process, and all it starts from now on, come after what else the
/// computer does.
pub fn behind() {
    const PROCESS: c_int = 0;
    // SAFETY: setpriority takes no pointer; 0 is this process.
    let _ = unsafe { setpriority(PROCESS, 0, 5) };
}

/// Goes on in a new process, which launchd collects once this one exits,
/// as it is to at once: `true` in the new process, `false` in this one.
/// Only while the process has one thread, before it has made anything.
pub fn fork_apart() -> io::Result<bool> {
    // SAFETY: the process has one thread, so the new one has all it had,
    // locks and memory in a state its one thread left them.
    match unsafe { fork() } {
        -1 => Err(io::Error::last_os_error()),
        0 => Ok(true),
        _ => Ok(false),
    }
}

/// A program started in a new pseudo-terminal. Moonship keeps the `master`
/// side; the program has the other side as its controlling terminal.
#[derive(Debug)]
pub struct Spawned {
    pub master: File,
    pub pid: Pid,
}

/// Our side of a new pseudo-terminal. A Mac refuses one now and then though
/// there is room: with ENXIO where another closes just as this one is to be
/// the first of sixteen more, and with -6, which is no error of anyone else's,
/// where two are opened at the same moment (`ptmx_get_ioctl` in XNU). It has
/// one a moment later.
fn new_master() -> io::Result<OwnedFd> {
    once_more_where_refused(|| {
        // SAFETY: posix_openpt takes no pointer; the fd it returns is ours alone.
        Ok(unsafe { OwnedFd::from_raw_fd(check(posix_openpt(O_RDWR | O_NOCTTY))?) })
    })
}

/// What `opens` says in the end: where all of them are taken it is refused
/// ten times, too.
fn once_more_where_refused<T>(mut opens: impl FnMut() -> io::Result<T>) -> io::Result<T> {
    let mut said = opens();
    for _ in 1..10 {
        if !said.as_ref().is_err_and(|why| matches!(why.raw_os_error(), Some(6 | -6))) {
            break;
        }
        said = opens();
    }
    said
}

/// Starts `program` in a new pseudo-terminal of the given size.
pub fn spawn_in_pty(
    program: &CStr,
    argv: &[CString],
    envp: &[CString],
    cwd: Option<&CStr>,
    size: Winsize,
) -> io::Result<Spawned> {
    let master = new_master()?;
    let m = master.as_raw_fd();
    set_cloexec(m, true)?;
    // SAFETY: grantpt and unlockpt take no pointer.
    check(unsafe { grantpt(m) })?;
    check(unsafe { unlockpt(m) })?;
    let mut name = [0 as c_char; 128];
    // SAFETY: `name` has room for `name.len()` bytes, NUL included.
    let result = unsafe { ptsname_r(m, name.as_mut_ptr(), name.len()) };
    if check(result)? != 0 {
        return Err(io::Error::from_raw_os_error(result));
    }
    // SAFETY: on success ptsname_r wrote a NUL-terminated string into `name`.
    let path = unsafe { CStr::from_ptr(name.as_ptr()) };
    let slave = OpenOptions::new()
        .read(true)
        .write(true)
        .custom_flags(O_NOCTTY)
        .open(Path::new(OsStr::from_bytes(path.to_bytes())))?;
    set_size(slave.as_raw_fd(), &size)?;

    // Everything the child needs is prepared here: after `fork` it may only
    // make async-signal-safe calls, so it must not allocate.
    let argv: Vec<*const c_char> = argv.iter().map(|a| a.as_ptr()).chain([ptr::null()]).collect();
    let envp: Vec<*const c_char> = envp.iter().map(|e| e.as_ptr()).chain([ptr::null()]).collect();
    let cwd = cwd.map_or(ptr::null(), CStr::as_ptr);

    // SAFETY: the Core is single-threaded, and the child calls only
    // async-signal-safe functions before it executes the program or exits.
    match check(unsafe { fork() })? {
        0 => unsafe { run_child(slave.as_raw_fd(), program.as_ptr(), &argv, &envp, cwd) },
        pid => Ok(Spawned { master: File::from(master), pid }),
    }
}

/// The forked child: make the pseudo-terminal its controlling terminal and
/// its standard input, output and error, then become the program.
unsafe fn run_child(
    slave: RawFd,
    program: *const c_char,
    argv: &[*const c_char],
    envp: &[*const c_char],
    cwd: *const c_char,
) -> ! {
    // SAFETY: every call below is async-signal-safe, and every pointer was
    // prepared by the parent before `fork` and outlives this function.
    unsafe {
        setsid();
        ioctl(slave, TIOCSCTTY, 0 as c_int);
        for fd in 0..3 {
            dup2(slave, fd);
        }
        if slave < 3 {
            // dup2 onto itself keeps the close-on-exec flag; clear it.
            fcntl(slave, F_SETFD, 0 as c_int);
        }
        // Start the program the way a fresh login would: default signal
        // handling (Rust ignores SIGPIPE), and no signal blocked.
        for sig in 1..NSIG {
            signal(sig, SIG_DFL);
        }
        let none = [0_u32; 32];
        sigprocmask(SIG_SETMASK, none.as_ptr(), ptr::null_mut());
        if !cwd.is_null() {
            chdir(cwd);
        }
        as_many_files_as_before();
        execve(program, argv.as_ptr(), envp.as_ptr());
        let msg = b"moonship: the program could not be started\r\n";
        write(2, msg.as_ptr().cast(), msg.len());
        _exit(127)
    }
}

/// Where a hangup is told, once this program hears one.
static HANGUPS: AtomicI32 = AtomicI32::new(-1);

extern "C" fn hung_up(_: c_int) {
    // SAFETY: `write` may be called in a handler, and the pipe's end stays
    // open as long as the program runs.
    unsafe { write(HANGUPS.load(Ordering::Relaxed), [0u8].as_ptr().cast(), 1) };
}

/// Hears a hangup from now on instead of ending by it: what is returned has
/// something to read once one came. What this program starts ends by one as
/// ever, as a handler is gone with `exec`.
pub fn hear_hangup() -> io::Result<io::PipeReader> {
    let (hears, tells) = io::pipe()?;
    HANGUPS.store(OwnedFd::from(tells).into_raw_fd(), Ordering::Relaxed);
    // SAFETY: the handler does nothing but write to that pipe.
    unsafe { signal(SIGHUP, hung_up as extern "C" fn(c_int) as usize) };
    Ok(hears)
}

/// The same for Control-C and for whoever has this program end: it has
/// something to finish first.
pub fn hear_the_end() -> io::Result<io::PipeReader> {
    const SIGINT: c_int = 2;
    let hears = hear_hangup()?;
    for sig in [SIGINT, SIGTERM] {
        // SAFETY: as in `hear_hangup`.
        unsafe { signal(sig, hung_up as extern "C" fn(c_int) as usize) };
    }
    Ok(hears)
}

/// Sets a terminal's size; its foreground process group gets SIGWINCH.
pub fn set_size(fd: RawFd, size: &Winsize) -> io::Result<()> {
    // SAFETY: TIOCSWINSZ reads one `struct winsize`.
    check(unsafe { ioctl(fd, TIOCSWINSZ, size as *const Winsize) }).map(drop)
}

/// The C library's broken-down time, as macOS and glibc lay it out.
#[repr(C)]
struct Tm {
    sec: c_int,
    min: c_int,
    hour: c_int,
    mday: c_int,
    mon: c_int,
    year: c_int,
    wday: c_int,
    yday: c_int,
    isdst: c_int,
    gmtoff: std::ffi::c_long,
    zone: *const std::ffi::c_char,
}

/// How far east of Greenwich this computer's clock is at `at` (seconds
/// since 1970), as its time zone says: read with no program started, which
/// the Core would wait for. 0 where it cannot be read.
pub fn utc_offset(at: u64) -> i64 {
    unsafe extern "C" {
        fn localtime_r(time: *const i64, out: *mut Tm) -> *mut Tm;
    }
    let time = i64::try_from(at).unwrap_or(i64::MAX);
    let mut tm = Tm { sec: 0, min: 0, hour: 0, mday: 0, mon: 0, year: 0, wday: 0, yday: 0, isdst: 0, gmtoff: 0, zone: std::ptr::null() };
    // SAFETY: localtime_r reads `time` and writes only the whole `tm` it is given.
    let told = unsafe { localtime_r(&time, &mut tm) };
    if told.is_null() { 0 } else { tm.gmtoff }
}

/// Ends this process at once, with `status`: nothing of it runs any more, what
/// it registered for its end neither.
pub fn leave(status: c_int) -> ! {
    // SAFETY: _exit takes a number and does not come back.
    unsafe { _exit(status) }
}

/// Reads the computer's time zone again, as it may have changed since this
/// process started (a laptop that travelled).
pub fn reread_time_zone() {
    unsafe extern "C" {
        fn tzset();
    }
    // SAFETY: tzset takes nothing and sets the C library's own zone.
    unsafe { tzset() };
}

/// Has `last` called as this program ends, once its tests are over.
#[cfg(test)]
pub fn at_exit(last: extern "C" fn()) {
    unsafe extern "C" {
        fn atexit(last: extern "C" fn()) -> c_int;
    }
    // SAFETY: `last` takes nothing, and is there for as long as the program.
    unsafe { atexit(last) };
}

/// The processor time this thread has used by now: what a test measures of
/// work that waits for nobody, as a clock on the wall runs on while a busy
/// computer does other things.
#[cfg(test)]
pub fn worked() -> Duration {
    unsafe extern "C" {
        fn clock_gettime(clock: c_int, time: *mut [i64; 2]) -> c_int;
    }
    const THIS_THREAD: c_int = if cfg!(target_os = "macos") { 16 } else { 3 };
    let mut time = [0; 2];
    // SAFETY: seconds and nanoseconds, each of 64 bits on both systems.
    assert_eq!(unsafe { clock_gettime(THIS_THREAD, &mut time) }, 0);
    Duration::new(time[0] as u64, time[1] as u32)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A Mac sets no time for the reads of a stream whose other end has gone.
    #[test]
    fn what_was_said_last_is_read_whenever_its_other_end_went() {
        use std::io::{Read as _, Write as _};
        let (mut ours, mut theirs) = UnixStream::pair().unwrap();
        theirs.write_all(b"the answer").unwrap();
        drop(theirs);
        ours.reads_within(Some(Duration::from_secs(5))).unwrap();
        ours.writes_within(Some(Duration::from_secs(5))).unwrap();
        let mut said = String::new();
        ours.read_to_string(&mut said).unwrap();
        assert_eq!(said, "the answer");
        assert!(ours.reads_within(Some(Duration::ZERO)).is_err(), "a mistake is told of all the same");
    }

    /// Whoever sets such a time asks [`Waits`], and not the stream: an answer
    /// that had come was lost on a Mac, now and then, where the other end had gone.
    #[test]
    fn whoever_says_how_long_a_stream_waits_does_it_so_that_none_of_it_is_lost() {
        fn all(folder: &Path, found: &mut Vec<std::path::PathBuf>) {
            for entry in std::fs::read_dir(folder).unwrap().flatten() {
                let path = entry.path();
                if path.is_dir() { all(&path, found) } else if path.extension().is_some_and(|kind| kind == "rs") { found.push(path) }
            }
        }
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut files = Vec::new();
        all(&root, &mut files);
        files.retain(|file| *file != root.join("sys.rs"));
        let asks = |file: &std::path::PathBuf| std::fs::read_to_string(file).unwrap().contains(".set_read_timeout(") || std::fs::read_to_string(file).unwrap().contains(".set_write_timeout(");
        files.retain(asks);
        assert!(files.is_empty(), "`reads_within` and `writes_within` of `sys::Waits` are for that: {files:#?}");
    }

    #[test]
    fn a_process_s_parent_is_told_as_ps_tells_it_for_root_s_processes_too() {
        let own = std::process::id() as Pid;
        assert_eq!(parent(own), process(own).map(|process| process.parent));
        let listed = std::process::Command::new("ps").args(["-axo", "pid=,ppid=,user="]).output().unwrap().stdout;
        let rows: Vec<(Pid, Pid, String)> = String::from_utf8_lossy(&listed)
            .lines()
            .filter_map(|row| {
                let mut words = row.split_whitespace();
                Some((words.next()?.parse().ok()?, words.next()?.parse().ok()?, words.next()?.to_owned()))
            })
            .collect();
        // Root's first, where this computer shows them: a Mac always does.
        let mut asked: Vec<_> = rows.iter().filter(|(pid, _, user)| user == "root" && *pid > 1).take(20).collect();
        assert!(cfg!(not(target_os = "macos")) || !asked.is_empty());
        asked.extend(rows.iter().filter(|(pid, _, user)| user != "root" && *pid > 1).take(20));
        // A process may end between the two looks: most are still there.
        let same = asked.iter().filter(|(pid, ppid, _)| parent(*pid) == Some(*ppid)).count();
        assert!(asked.is_empty() || same * 2 > asked.len(), "{same} of {}", asked.len());
    }

    /// As a server of any kind has it: at one address or all, in either
    /// family, and no longer once it ended.
    #[test]
    fn a_port_is_taken_as_long_as_a_server_listens_on_it_at_any_address() {
        // What another test starts just then has the port too, until its
        // program runs.
        let soon = |so: &dyn Fn() -> bool| crate::patience::comes(so);
        for at in ["127.0.0.1:0", "0.0.0.0:0", "[::1]:0", "[::]:0"] {
            // A computer without the second family has no such server.
            let Ok(server) = std::net::TcpListener::bind(at) else { continue };
            let port = server.local_addr().unwrap().port();
            assert!(port_taken(port), "{at}");
            assert!(port_taken(port), "{at}: looking does not free it");
            drop(server);
            assert!(soon(&|| !port_taken(port)), "{at}: free again");
            // Looking leaves it to the next server.
            assert!(soon(&|| std::net::TcpListener::bind(("127.0.0.1", port)).is_ok()), "{at}: left free");
        }
    }

    /// A program that this one began is told by its connection, and no other
    /// program is, nor this one itself.
    #[test]
    fn the_kernel_tells_which_child_of_this_process_connects() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let connects_to = |port: u16| std::process::Command::new("bash").args(["-c", &format!("exec 3<>/dev/tcp/127.0.0.1/{port}; exec sleep 60")]).spawn().unwrap();
        let [mut child, mut other] = [connects_to(port), std::process::Command::new("sleep").arg("60").spawn().unwrap()];
        let (_client, from) = listener.accept().unwrap();
        let own = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
        let [pid, idle] = [&child, &other].map(|child| child.id() as Pid);
        assert_eq!(connects(from.port(), port, |_| true), Some(pid));
        assert_eq!(connects(from.port(), port, |pid| pid == idle), None);
        // What another test makes just then is a copy of this one, with its
        // sockets, until a program of its own runs in it.
        let runs = |pid| !only_made(pid);
        assert_eq!(connects(port, from.port(), runs), None);
        assert_eq!(connects(own.local_addr().unwrap().port(), port, runs), None);
        for child in [&mut child, &mut other] {
            child.kill().unwrap();
            child.wait().unwrap();
        }
    }

    #[test]
    fn this_computer_tells_when_it_started() {
        let started = process(std::process::id() as Pid).unwrap().started;
        let booted = booted_at().unwrap();
        // After 2020, and before this very program.
        assert!((1_577_836_800_000_000..=started).contains(&booted), "{booted} {started}");
    }

    #[test]
    fn a_process_tells_the_files_it_holds_open_and_no_more_once_it_closed_them() {
        let path = std::env::temp_dir().join(format!("ms-open-{}", std::process::id()));
        let file = std::fs::File::create(&path).unwrap();
        let path = std::fs::canonicalize(&path).unwrap();
        let own = std::process::id() as Pid;
        assert!(open_files(own).contains(&path), "{:?}", open_files(own));
        // More than one look at the list holds.
        let many: Vec<_> = (0..300).map_while(|_| std::fs::File::open("/dev/null").ok()).collect();
        let last = std::fs::File::open(&path).unwrap();
        drop(file);
        assert!(many.len() == 300 && open_files(own).contains(&path));
        drop(last);
        std::fs::remove_file(&path).unwrap();
        assert!(!open_files(own).contains(&path));
        assert!(open_files(Pid::MAX).is_empty());
    }

    #[test]
    fn the_free_bytes_of_a_disk_are_as_df_tells_them() {
        let dir = std::env::temp_dir();
        let told = std::process::Command::new("df").arg("-Pk").arg(&dir).output().unwrap();
        let told = String::from_utf8(told.stdout).unwrap();
        let kib: u64 = told.lines().nth(1).and_then(|line| line.split_whitespace().nth(3)).and_then(|n| n.parse().ok()).unwrap();
        let free = free_bytes(&dir).unwrap();
        assert!(free.abs_diff(kib * 1024) < 256 << 20, "{free} {kib} KiB");
    }

    #[test]
    fn now_is_told_on_the_clock_of_a_process_s_start() {
        // Linux tells both to the hundredth of a second; one tick more.
        const TICK: u64 = 10_000;
        for _ in 0..20 {
            let before = now();
            let mut child = std::process::Command::new("/bin/sleep").arg("1").spawn().unwrap();
            let started = process(child.id() as Pid).unwrap().started;
            let after = now();
            let _ = child.kill();
            let _ = child.wait();
            assert!(before <= started + TICK && started <= after + TICK, "{before} {started} {after}");
        }
    }

    #[test]
    fn the_memory_a_process_takes_is_told_until_it_is_gone() {
        let held = vec![1u8; 32 << 20];
        assert!(footprint(std::process::id() as Pid) >= held.len() as u64 / 2 + u64::from(held[7]));
        assert_eq!(footprint(Pid::MAX), 0);
    }

    #[test]
    fn a_process_that_was_only_made_is_told_from_one_whose_program_runs() {
        use std::io::{Read as _, Write as _};
        use std::os::unix::process::CommandExt as _;
        let ((mut hears, mut says), (mut held, mut goes_on)) = (io::pipe().unwrap(), io::pipe().unwrap());
        let mut command = std::process::Command::new("cat");
        command.stdin(std::process::Stdio::piped());
        // SAFETY: it asks for its number, writes that and reads, and no more.
        unsafe {
            command.pre_exec(move || {
                says.write_all(&std::process::id().to_ne_bytes())?;
                held.read_exact(&mut [0])
            });
        }
        let made = std::thread::spawn(move || command.spawn().unwrap());
        let mut pid = [0; 4];
        hears.read_exact(&mut pid).unwrap();
        let pid = u32::from_ne_bytes(pid) as Pid;
        assert!(only_made(pid));
        goes_on.write_all(b".").unwrap();
        let mut child = made.join().unwrap();
        assert_eq!(child.id() as Pid, pid);
        // Linux 7.4 closes what the next program does not get, which is what
        // whoever began it waits for, some microseconds before that stands there.
        assert!(crate::patience::comes(|| !only_made(pid)), "its program never runs");
        let _ = child.kill();
        let _ = child.wait();
        assert!(!only_made(pid) && !only_made(Pid::MAX));
    }

    #[test]
    fn a_pseudo_terminal_that_is_refused_for_a_moment_is_asked_for_again() {
        let asks = |refused: &[c_int]| {
            let (mut refused, mut asked) = (refused.iter(), 0);
            let said = once_more_where_refused(|| {
                asked += 1;
                refused.next().map_or(Ok(()), |code| Err(io::Error::from_raw_os_error(*code)))
            });
            (said.map_err(|why| why.raw_os_error()), asked)
        };
        assert_eq!(asks(&[]), (Ok(()), 1));
        assert_eq!(asks(&[6, -6]), (Ok(()), 3));
        // All are taken, or this program has no room for another file.
        assert_eq!(asks(&[6; 20]), (Err(Some(6)), 10));
        assert_eq!(asks(&[24]), (Err(Some(24)), 1));
    }

    #[test]
    fn who_speaks_with_a_process_is_told_from_the_terminal_and_a_file() {
        use std::process::{Command, Stdio};
        let mut child = Command::new("cat").stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::piped()).spawn().unwrap();
        // Told as soon as it is the program, and not the copy of this one.
        let told = |pid: Pid, wanted: [Stream; 3]| crate::patience::comes(|| streams(pid) == wanted);
        assert!(told(child.id() as Pid, [Stream::Program, Stream::Other, Stream::Program]), "{:?}", streams(child.id() as Pid));
        let _ = child.kill();
        let _ = child.wait();
        let there = spawn_in_pty(c"/bin/cat", &[c"cat".to_owned()], &[], None, Winsize { ws_row: 24, ws_col: 80, ws_xpixel: 0, ws_ypixel: 0 }).unwrap();
        assert!(told(there.pid, [Stream::Terminal; 3]), "{:?}", streams(there.pid));
        drop(there);
        assert_eq!(streams(Pid::MAX), [Stream::Other; 3]);
    }

    #[test]
    fn a_process_that_listens_on_a_port_is_told_from_one_that_does_not() {
        let mut child = std::process::Command::new("/bin/sleep").arg("5").spawn().unwrap();
        for of in ["127.0.0.1:0", "[::1]:0"] {
            let Ok(listener) = std::net::TcpListener::bind(of) else { continue };
            let _to = std::net::TcpStream::connect(listener.local_addr().unwrap()).unwrap();
            assert!(listens(std::process::id() as Pid));
        }
        assert!(!listens(child.id() as Pid) && !listens(Pid::MAX));
        let _ = child.kill();
        let _ = child.wait();
    }

    #[test]
    fn a_process_s_environment_tells_its_variables_by_their_whole_names() {
        let kept = b"HOMER=simpson\0HOME=/home/ada\0EMPTY=\0\0LATER=no\0";
        assert_eq!(variable_in(kept, "HOME").as_deref(), Some(&b"/home/ada"[..]));
        assert_eq!(variable_in(kept, "EMPTY").as_deref(), Some(&b""[..]));
        assert_eq!((variable_in(kept, "HOM"), variable_in(kept, "LATER")), (None, None));
        let own = std::process::id() as Pid;
        assert_eq!(variable(own, "PATH"), std::env::var_os("PATH"));
        assert_eq!(variable(own, "MOONSHIP_NOBODY_SET_THIS"), None);
        assert_eq!(variable(Pid::MAX, "PATH"), None);
    }

    /// As a Mac's kernel tells them, also of a program that wrote another
    /// name over its arguments, as node does.
    #[test]
    fn a_process_that_named_itself_anew_still_tells_its_variables() {
        let told = |count: i32, rest: &[u8]| {
            let raw = [&count.to_ne_bytes()[..], b"/usr/bin/node\0\0\0", rest].concat();
            let (arguments, environment) = arguments_in(&raw).unwrap();
            (arguments.iter().map(|argument| String::from_utf8_lossy(argument).into_owned()).collect::<Vec<_>>().join("|"), variable_in(environment, "HOME"))
        };
        let home = Some(b"/home/ada".to_vec());
        assert_eq!(told(3, b"node\0--flag\0/bin/pi\0PATH=/bin\0HOME=/home/ada\0\0"), ("node|--flag|/bin/pi".into(), home.clone()));
        assert_eq!(told(3, b"pi\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0PATH=/bin\0HOME=/home/ada\0\0"), ("pi||".into(), home.clone()));
        assert_eq!((told(1, b"pi\0HOME=/home/ada\0\0"), told(1, b"pi\0\0HOME=/home/ada\0")), (("pi".into(), home), ("pi".into(), None)));
        assert!(arguments_in(&3i32.to_ne_bytes()).is_none());
    }

    /// As a shell holds what Ctrl-Z stopped: a child leading a group of its
    /// own, which the kernel holds until it is let go on.
    #[test]
    fn a_job_stopped_as_ctrl_z_stops_one_is_told_by_the_one_that_started_it() {
        use std::os::unix::process::CommandExt;
        let signal = |word: &str, pid: Pid| assert!(std::process::Command::new("kill").args([word, &pid.to_string()]).status().unwrap().success());
        let own = std::process::id() as Pid;
        let mut job = std::process::Command::new("sleep").arg("30").process_group(0).spawn().unwrap();
        let pid = job.id() as Pid;
        let told = |stopped: bool| crate::patience::comes(|| holds_stopped(own, pid) == stopped);
        assert!(told(false) && !process(pid).unwrap().stopped);
        signal("-STOP", pid);
        assert!(told(true) && process(pid).unwrap().stopped && stopped_job(own) == Some(pid));
        signal("-CONT", pid);
        assert!(told(false) && stopped_job(own).is_none());
        let _ = job.kill();
        let _ = job.wait();
    }
}
