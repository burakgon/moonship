//! The few libSystem calls that Rust's standard library does not offer,
//! declared by hand instead of through the `libc` crate (see
//! docs/dependencies.md). Every layout and constant below was checked against
//! the macOS SDK headers. This is the only module allowed to use `unsafe`.
#![allow(unsafe_code)]

use std::ffi::{CStr, CString, OsStr, c_char, c_int, c_uint, c_ulong, c_void};
use std::fs::{File, OpenOptions};
use std::io;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd, RawFd};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;
use std::ptr;
use std::time::Duration;

pub type Pid = i32;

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

#[repr(C)]
struct Timespec {
    tv_sec: i64,
    tv_nsec: i64,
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
/// `open`'s flag for a descriptor only watched for events.
pub const O_EVTONLY: i32 = 0x8000;
pub const NOTE_EXIT: u32 = 0x8000_0000;
pub const NOTE_EXITSTATUS: u32 = 0x0400_0000;

pub const ESRCH: c_int = 3;
pub const SIGHUP: c_int = 1;
pub const SIGKILL: c_int = 9;
pub const SIGCONT: c_int = 19;
pub const SIGWINCH: c_int = 28;

const O_RDWR: c_int = 0x2;
const O_NONBLOCK: c_int = 0x4;
const O_NOCTTY: c_int = 0x2_0000;
const F_GETFD: c_int = 1;
const F_SETFD: c_int = 2;
const F_GETFL: c_int = 3;
const F_SETFL: c_int = 4;
const FD_CLOEXEC: c_int = 1;
const TIOCSWINSZ: c_ulong = 0x8008_7467;
const TIOCGWINSZ: c_ulong = 0x4008_7468;
const TCSADRAIN: c_int = 1;
const TIOCSCTTY: c_ulong = 0x2000_7461;
const SIG_DFL: usize = 0;
const SIG_SETMASK: c_int = 3;
const LOCK_EX: c_int = 2;
const LOCK_NB: c_int = 4;
const NSIG: c_int = 32;

unsafe extern "C" {
    fn getsockopt(fd: c_int, level: c_int, name: c_int, value: *mut c_void, len: *mut c_uint) -> c_int;
    fn setsockopt(fd: c_int, level: c_int, name: c_int, value: *const c_void, len: c_uint) -> c_int;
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
    fn kqueue() -> c_int;
    fn kevent(
        kq: c_int,
        changes: *const Kevent,
        nchanges: c_int,
        events: *mut Kevent,
        nevents: c_int,
        timeout: *const Timespec,
    ) -> c_int;
    fn waitpid(pid: Pid, status: *mut c_int, options: c_int) -> Pid;
    fn kill(pid: Pid, sig: c_int) -> c_int;
    fn flock(fd: c_int, operation: c_int) -> c_int;
    fn tcgetattr(fd: c_int, termios: *mut Termios) -> c_int;
    fn tcsetattr(fd: c_int, action: c_int, termios: *const Termios) -> c_int;
    fn cfmakeraw(termios: *mut Termios);
    fn proc_pidinfo(pid: c_int, flavor: c_int, arg: u64, buffer: *mut c_void, size: c_int) -> c_int;
    fn getentropy(buffer: *mut c_void, size: usize) -> c_int;
    fn getuid() -> u32;
    fn access(path: *const c_char, mode: c_int) -> c_int;
    fn mmap(addr: *mut c_void, len: usize, prot: c_int, flags: c_int, fd: c_int, offset: i64) -> *mut c_void;
    fn munmap(addr: *mut c_void, len: usize) -> c_int;
    /// CommonCrypto's, in libSystem.
    fn CC_SHA256(data: *const c_void, len: u32, digest: *mut u8) -> *mut u8;
}

/// `PROC_PIDTBSDINFO`: a process's `struct proc_bsdinfo`.
const PROC_PIDTBSDINFO: c_int = 3;

/// `PROC_PIDVNODEPATHINFO`: a process's `struct proc_vnodepathinfo`, its
/// working folder and its root, each a `struct vnode_info_path`.
const PROC_PIDVNODEPATHINFO: c_int = 9;

/// The size of a `struct proc_vnodepathinfo`, and where in it the working
/// folder's path begins: after the folder's `struct vnode_info`. The path
/// takes `MAXPATHLEN` bytes, ended by a NUL.
const VNODE_PATH_INFO: usize = 2352;
const WORKING_FOLDER: usize = 152;
const MAXPATHLEN: usize = 1024;

/// `struct proc_bsdinfo`, from `<sys/proc_info.h>`.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
struct ProcBsdInfo {
    flags: u32,
    status: u32,
    xstatus: u32,
    pid: u32,
    ppid: u32,
    uid: u32,
    gid: u32,
    ruid: u32,
    rgid: u32,
    svuid: u32,
    svgid: u32,
    rfu_1: u32,
    comm: [u8; 16],
    name: [u8; 32],
    nfiles: u32,
    pgid: u32,
    pjobc: u32,
    tdev: u32,
    tpgid: u32,
    nice: i32,
    start_tvsec: u64,
    start_tvusec: u64,
}

const _: () = assert!(std::mem::size_of::<ProcBsdInfo>() == 136);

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
}

/// What the kernel tells of process `pid`, if it is still running: of one
/// that has exited, still to be collected by its parent, it tells nothing.
pub fn process(pid: Pid) -> Option<Process> {
    let mut info = std::mem::MaybeUninit::<ProcBsdInfo>::zeroed();
    let size = std::mem::size_of::<ProcBsdInfo>() as c_int;
    // SAFETY: the buffer holds one `struct proc_bsdinfo`, as `size` says.
    let told = unsafe { proc_pidinfo(pid, PROC_PIDTBSDINFO, 0, info.as_mut_ptr().cast(), size) };
    if told != size {
        return None;
    }
    // SAFETY: the kernel filled all of it, and zeroed bytes were valid.
    let info = unsafe { info.assume_init() };
    let text = |bytes: &[u8]| String::from_utf8_lossy(&bytes[..bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len())]).into_owned();
    // The longer name, when the process has one; else the command's.
    let name = Some(text(&info.name)).filter(|name| !name.is_empty()).unwrap_or_else(|| text(&info.comm));
    let started = info.start_tvsec.saturating_mul(1_000_000).saturating_add(info.start_tvusec);
    Some(Process { name, parent: info.ppid as Pid, foreground: info.tpgid as Pid, started })
}

/// Fills `bytes` from the kernel's random source, at most 256 of them.
pub fn random(bytes: &mut [u8]) -> io::Result<()> {
    // SAFETY: the buffer holds as many bytes as it is said to.
    check(unsafe { getentropy(bytes.as_mut_ptr().cast(), bytes.len()) }).map(drop)
}

/// The SHA-256 digest of `data`.
pub fn sha256(data: &[u8]) -> [u8; 32] {
    let mut digest = [0u8; 32];
    let len = u32::try_from(data.len()).expect("less than 4 GiB to digest");
    // SAFETY: `data` holds `len` bytes, and the digest takes its 32.
    unsafe { CC_SHA256(data.as_ptr().cast(), len, digest.as_mut_ptr()) };
    digest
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
const MAP_ANON: c_int = 0x1000;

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

/// The user this process runs as.
pub fn uid() -> u32 {
    // SAFETY: getuid cannot fail.
    unsafe { getuid() }
}

/// How much a socket between Moonship's processes holds each way: macOS
/// gives a Unix socket 8 KiB, which had a Terminal's output go from the
/// Keeper to the Core, and from the Core to the App, 8 KiB a wakeup of
/// each. Only what is in flight takes memory.
pub const SOCKET_BUFFER: c_int = 1 << 20;

/// Lets socket `fd` hold [`SOCKET_BUFFER`] bytes each way.
pub fn socket_buffers(fd: RawFd) -> io::Result<()> {
    const SOL_SOCKET: c_int = 0xffff;
    const SO_SNDBUF: c_int = 0x1001;
    const SO_RCVBUF: c_int = 0x1002;
    for option in [SO_SNDBUF, SO_RCVBUF] {
        let size = SOCKET_BUFFER;
        // SAFETY: an int, by its address and size, which setsockopt reads.
        let set = unsafe { setsockopt(fd, SOL_SOCKET, option, (&raw const size).cast(), size_of::<c_int>() as c_uint) };
        if set != 0 {
            return Err(io::Error::last_os_error());
        }
    }
    Ok(())
}

/// The working folder of process `pid`, if it still runs and its path is
/// text.
pub fn folder(pid: Pid) -> Option<String> {
    let mut info = [0u8; VNODE_PATH_INFO];
    // SAFETY: the buffer holds one `struct proc_vnodepathinfo`, as its size
    // says.
    let told = unsafe { proc_pidinfo(pid, PROC_PIDVNODEPATHINFO, 0, info.as_mut_ptr().cast(), VNODE_PATH_INFO as c_int) };
    if told != VNODE_PATH_INFO as c_int {
        return None;
    }
    let path = &info[WORKING_FOLDER..WORKING_FOLDER + MAXPATHLEN];
    let path = &path[..path.iter().position(|&b| b == 0)?];
    String::from_utf8(path.to_vec()).ok().filter(|path| path.starts_with('/'))
}

/// Can this user execute the file? X_OK is 1 on macOS.
pub fn executable(path: &Path) -> bool {
    let Ok(name) = CString::new(path.as_os_str().as_bytes()) else { return false };
    // SAFETY: name is NUL-terminated and lives through the call.
    path.is_file() && unsafe { access(name.as_ptr(), 1) == 0 }
}

/// `struct termios`.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
struct Termios {
    c_iflag: c_ulong,
    c_oflag: c_ulong,
    c_cflag: c_ulong,
    c_lflag: c_ulong,
    c_cc: [u8; 20],
    c_ispeed: c_ulong,
    c_ospeed: c_ulong,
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
        let mut saved = Termios { c_iflag: 0, c_oflag: 0, c_cflag: 0, c_lflag: 0, c_cc: [0; 20], c_ispeed: 0, c_ospeed: 0 };
        // SAFETY: tcgetattr fills the `struct termios` it is given.
        check(unsafe { tcgetattr(fd, &mut saved) })?;
        let mut raw = saved;
        // SAFETY: cfmakeraw only changes the flags of the struct it is given.
        unsafe { cfmakeraw(&mut raw) };
        if editor {
            raw.c_oflag = saved.c_oflag;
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

/// Whether `fd` is closed when this process executes another program.
pub fn set_cloexec(fd: RawFd, on: bool) -> io::Result<()> {
    // SAFETY: F_GETFD and F_SETFD take no pointer; a bad fd is reported as EBADF.
    let flags = check(unsafe { fcntl(fd, F_GETFD) })?;
    let flags = if on { flags | FD_CLOEXEC } else { flags & !FD_CLOEXEC };
    check(unsafe { fcntl(fd, F_SETFD, flags) }).map(drop)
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

pub fn signal_process(pid: Pid, sig: c_int) -> io::Result<()> {
    // SAFETY: kill takes no pointer.
    check(unsafe { kill(pid, sig) }).map(drop)
}

pub fn signal_group(group: Pid, sig: c_int) -> io::Result<()> {
    // SAFETY: kill takes no pointer. A negative pid names a process group.
    check(unsafe { kill(-group, sig) }).map(drop)
}

// A consultation runs exactly one provider at a time in its own process
// group so stopping it leaves the interactive Helper intact. A hangup
// from the Keeper must still reach that group when the card is closed.
static PROVIDER: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(0);

pub fn helper_hangup() {
    extern "C" fn hangup(_: c_int) {
        let group = PROVIDER.load(std::sync::atomic::Ordering::SeqCst);
        // SAFETY: kill and _exit are async-signal-safe. No locks, allocation
        // or Rust destructors run in this signal handler.
        unsafe {
            if group > 1 { kill(-group, SIGKILL); }
            _exit(1)
        }
    }
    // SAFETY: hangup has the required C signal handler signature.
    unsafe { signal(SIGHUP, hangup as *const () as usize); }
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
    let argv: Vec<*const c_char> = argv.iter().map(|a| a.as_ptr()).chain([std::ptr::null()]).collect();
    let envp: Vec<*const c_char> = envp.iter().map(|e| e.as_ptr()).chain([std::ptr::null()]).collect();
    // SAFETY: every pointer is to a NUL-terminated string, both arrays end
    // with NULL, and all of it outlives the call.
    unsafe { execve(path.as_ptr(), argv.as_ptr(), envp.as_ptr()) };
    io::Error::last_os_error()
}

/// Starts a new session, so the process is no longer tied to the terminal of
/// whoever started it. Meant for `CommandExt::pre_exec`.
pub fn detach() -> io::Result<()> {
    // SAFETY: setsid takes no arguments and is async-signal-safe.
    check(unsafe { setsid() }).map(drop)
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

/// A kernel event queue.
#[derive(Debug)]
pub struct Kqueue(OwnedFd);

impl Kqueue {
    pub fn new() -> io::Result<Self> {
        // SAFETY: kqueue takes no arguments; the fd it returns is ours alone.
        let fd = unsafe { OwnedFd::from_raw_fd(check(kqueue())?) };
        set_cloexec(fd.as_raw_fd(), true)?;
        Ok(Self(fd))
    }

    /// Applies one change to the set of watched events.
    pub fn change(&self, ident: usize, filter: i16, flags: u16, fflags: u32) -> io::Result<()> {
        let change = Kevent { ident, filter, flags, fflags, data: 0, udata: 0 };
        // SAFETY: one valid change in, no events out.
        check(unsafe { kevent(self.0.as_raw_fd(), &change, 1, ptr::null_mut(), 0, ptr::null()) })
            .map(drop)
    }

    /// Delivers one EVFILT_TIMER event for `ident` after `delay`.
    pub fn after(&self, ident: usize, delay: Duration) -> io::Result<()> {
        let ms = isize::try_from(delay.as_millis()).unwrap_or(isize::MAX);
        let change = Kevent { ident, filter: EVFILT_TIMER, flags: EV_ADD | EV_ONESHOT, fflags: 0, data: ms, udata: 0 };
        // SAFETY: one valid change in, no events out.
        check(unsafe { kevent(self.0.as_raw_fd(), &change, 1, ptr::null_mut(), 0, ptr::null()) })
            .map(drop)
    }

    /// Waits for events; an interrupted wait returns none.
    pub fn wait(&self, events: &mut [Kevent], timeout: Option<Duration>) -> io::Result<usize> {
        let ts = timeout.map(|t| Timespec { tv_sec: t.as_secs() as i64, tv_nsec: t.subsec_nanos() as i64 });
        let ts_ptr = ts.as_ref().map_or(ptr::null(), |t| t as *const Timespec);
        let len = c_int::try_from(events.len()).unwrap_or(c_int::MAX);
        // SAFETY: `events` has room for `len` entries; `ts_ptr` is null or valid.
        match check(unsafe { kevent(self.0.as_raw_fd(), ptr::null(), 0, events.as_mut_ptr(), len, ts_ptr) }) {
            Ok(n) => Ok(n as usize),
            Err(e) if e.kind() == io::ErrorKind::Interrupted => Ok(0),
            Err(e) => Err(e),
        }
    }
}

/// A program started in a new pseudo-terminal. Moonship keeps the `master`
/// side; the program has the other side as its controlling terminal.
#[derive(Debug)]
pub struct Spawned {
    pub master: File,
    pub pid: Pid,
}

/// Starts `program` in a new pseudo-terminal of the given size.
pub fn spawn_in_pty(
    program: &CStr,
    argv: &[CString],
    envp: &[CString],
    cwd: Option<&CStr>,
    size: Winsize,
) -> io::Result<Spawned> {
    // SAFETY: posix_openpt takes no pointer; the fd it returns is ours alone.
    let master = unsafe { OwnedFd::from_raw_fd(check(posix_openpt(O_RDWR | O_NOCTTY))?) };
    let m = master.as_raw_fd();
    set_cloexec(m, true)?;
    // SAFETY: grantpt and unlockpt take no pointer.
    check(unsafe { grantpt(m) })?;
    check(unsafe { unlockpt(m) })?;
    let mut name = [0 as c_char; 128];
    // SAFETY: `name` has room for `name.len()` bytes, NUL included.
    check(unsafe { ptsname_r(m, name.as_mut_ptr(), name.len()) })?;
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
        let none: u32 = 0;
        sigprocmask(SIG_SETMASK, &none, ptr::null_mut());
        if !cwd.is_null() {
            chdir(cwd);
        }
        execve(program, argv.as_ptr(), envp.as_ptr());
        let msg = b"moonship: the program could not be started\r\n";
        write(2, msg.as_ptr().cast(), msg.len());
        _exit(127)
    }
}

/// Sets a terminal's size; its foreground process group gets SIGWINCH.
pub fn set_size(fd: RawFd, size: &Winsize) -> io::Result<()> {
    // SAFETY: TIOCSWINSZ reads one `struct winsize`.
    check(unsafe { ioctl(fd, TIOCSWINSZ, size as *const Winsize) }).map(drop)
}

/// PID of the process that connected this local stream (sys/un.h).
pub fn peer_pid(fd: RawFd) -> Option<u32> {
    let mut pid: Pid = 0;
    let mut size = size_of::<Pid>() as c_uint;
    // SAFETY: SOL_LOCAL, LOCAL_PEERPID and writable storage for one pid_t.
    let ok = unsafe { getsockopt(fd, 0, 2, (&raw mut pid).cast(), &mut size) };
    (ok == 0 && size as usize == size_of::<Pid>() && pid > 1).then_some(pid as u32)
}
