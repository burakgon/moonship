//! Darwin process metadata, socket credentials and event delivery.
use super::*;
use std::ffi::c_short;
use std::io::Read;

#[repr(C)]
struct Timespec {
    tv_sec: i64,
    tv_nsec: i64,
}

/// `open`'s flag for a descriptor only watched for events.
pub const O_EVTONLY: i32 = 0x8000;
pub const SIGCONT: c_int = 19;
pub(super) const O_NONBLOCK: c_int = 0x4;
pub(super) const O_NOCTTY: c_int = 0x2_0000;
pub(super) const TIOCSWINSZ: c_ulong = 0x8008_7467;
pub(super) const TIOCGWINSZ: c_ulong = 0x4008_7468;
pub(super) const TIOCSCTTY: c_ulong = 0x2000_7461;
pub(super) const SIG_SETMASK: c_int = 3;
pub(super) const NSIG: c_int = 32;
pub(super) const MAP_ANON: c_int = 0x1000;
pub(super) const AF_INET6: c_int = 30;
pub(super) const IPV6_V6ONLY: c_int = 27;

unsafe extern "C" {
    fn kqueue() -> c_int;
    fn kevent(
        kq: c_int,
        changes: *const Kevent,
        nchanges: c_int,
        events: *mut Kevent,
        nevents: c_int,
        timeout: *const Timespec,
    ) -> c_int;
    fn proc_pidinfo(pid: c_int, flavor: c_int, arg: u64, buffer: *mut c_void, size: c_int) -> c_int;
    fn sysctl(name: *mut c_int, parts: u32, old: *mut c_void, size: *mut usize, new: *mut c_void, new_size: usize) -> c_int;
    fn sysctlbyname(name: *const c_char, old: *mut c_void, size: *mut usize, new: *mut c_void, new_size: usize) -> c_int;
    fn proc_listpgrppids(group: Pid, buffer: *mut c_void, size: c_int) -> c_int;
    fn proc_listchildpids(pid: Pid, buffer: *mut c_void, size: c_int) -> c_int;
    fn proc_listallpids(buffer: *mut c_void, size: c_int) -> c_int;
    fn proc_pidpath(pid: c_int, buffer: *mut c_void, size: u32) -> c_int;
    fn proc_pidfdinfo(pid: c_int, fd: c_int, flavor: c_int, buffer: *mut c_void, size: c_int) -> c_int;
    fn proc_pid_rusage(pid: c_int, flavor: c_int, usage: *mut c_void) -> c_int;
    /// CommonCrypto's, in libSystem.
    fn CC_SHA256(data: *const c_void, len: u32, digest: *mut u8) -> *mut u8;
    fn notify_register_file_descriptor(name: *const c_char, fd: *mut c_int, flags: c_int, token: *mut c_int) -> u32;
    fn notify_cancel(token: c_int) -> u32;
    fn posix_spawnattr_init(attributes: *mut *mut c_void) -> c_int;
    fn posix_spawnattr_setflags(attributes: *mut *mut c_void, flags: c_short) -> c_int;
    fn posix_spawnattr_destroy(attributes: *mut *mut c_void) -> c_int;
    fn posix_spawn(
        pid: *mut Pid,
        path: *const c_char,
        actions: *const c_void,
        attributes: *const *mut c_void,
        argv: *const *const c_char,
        envp: *const *const c_char,
    ) -> c_int;
    fn dlsym(library: *mut c_void, name: *const c_char) -> *mut c_void;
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

pub fn shell_alone(shell: Pid) -> bool {
    let mut pids = [0 as Pid; 2];
    // SAFETY: at most two PIDs can be written to this buffer of two.
    let count = unsafe { proc_listpgrppids(shell, pids.as_mut_ptr().cast(), size_of_val(&pids) as c_int) };
    count == 1 && pids[0] == shell
}

use std::os::unix::ffi::OsStrExt;

/// The file of the program process `pid` runs, as the kernel knows it. It
/// may know none where that is deleted, as an update deletes the version of
/// before: then the path this user's process was started from.
pub fn program_path(pid: Pid) -> Option<std::path::PathBuf> {
    let mut path = [0u8; 4096];
    // SAFETY: the kernel writes at most `size` bytes to the buffer.
    let told = unsafe { proc_pidpath(pid, path.as_mut_ptr().cast(), path.len() as u32) };
    let named = |bytes: &[u8]| std::path::PathBuf::from(std::ffi::OsStr::from_bytes(bytes));
    if let Some(bytes) = usize::try_from(told).ok().filter(|&n| n > 0).and_then(|n| path.get(..n)) {
        return Some(named(bytes));
    }
    let raw = started_with(pid)?;
    raw.get(4..)?.split(|&b| b == 0).next().filter(|path| !path.is_empty()).map(named)
}

/// The processes whose parent is `pid`, and those of process group
/// `pid`: one call each, for a few hundred at most.
pub fn children(pid: Pid) -> Vec<Pid> {
    let mut found = Vec::new();
    let mut pids = [0 as Pid; 512];
    // SAFETY: the kernel writes at most `size` bytes of pids to the buffer.
    let told = unsafe { proc_listchildpids(pid, pids.as_mut_ptr().cast(), size_of_val(&pids) as c_int) };
    found.extend(pids.iter().take(told.max(0) as usize).copied().filter(|&p| p > 0));
    let mut pids = [0 as Pid; 512];
    // SAFETY: as above, for the members of the group.
    let told = unsafe { proc_listpgrppids(pid, pids.as_mut_ptr().cast(), size_of_val(&pids) as c_int) };
    found.extend(pids.iter().take(told.max(0) as usize).copied().filter(|&p| p > 0 && p != pid));
    found
}

/// Now, on the clock `process` tells starts by: the time of day.
pub fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |since| since.as_micros() as u64)
}

/// The parent of process `pid`, whoever's it is: the kernel tells it of
/// root's processes too, as `ps` reads it, where `process` tells nothing.
pub fn parent(pid: Pid) -> Option<Pid> {
    // CTL_KERN, KERN_PROC, KERN_PROC_PID: one `struct kinfo_proc`, 648
    // bytes on 64-bit macOS, whose `kp_eproc.e_ppid` is at 560.
    let mut asked = [1, 14, 1, pid];
    let mut info = [0u8; 648];
    let mut size = info.len();
    // SAFETY: the buffer holds as many bytes as `size` says.
    let told = unsafe { sysctl(asked.as_mut_ptr(), 4, info.as_mut_ptr().cast(), &mut size, std::ptr::null_mut(), 0) };
    if told != 0 || size != info.len() {
        return None;
    }
    Some(Pid::from_ne_bytes(info[560..564].try_into().ok()?))
}

/// When this computer started, on the clock `process` tells starts by. Its
/// first process is root's, of which that tells nothing.
pub fn booted_at() -> Option<u64> {
    // CTL_KERN, KERN_BOOTTIME: one `struct timeval`, the seconds in eight
    // bytes and the microseconds in four, with four to fill it up.
    let mut asked = [1, 21];
    let mut time = [0u8; 16];
    let mut size = time.len();
    // SAFETY: the buffer holds as many bytes as `size` says.
    let told = unsafe { sysctl(asked.as_mut_ptr(), 2, time.as_mut_ptr().cast(), &mut size, std::ptr::null_mut(), 0) };
    if told != 0 || size != time.len() {
        return None;
    }
    let seconds = i64::from_ne_bytes(time[..8].try_into().ok()?);
    let micros = i32::from_ne_bytes(time[8..12].try_into().ok()?);
    Some(u64::try_from(seconds).ok()? * 1_000_000 + u64::try_from(micros).ok()?)
}

/// What the kernel tells of process `pid`, if it is still running: of one
/// that has exited, still to be collected by its parent, it tells nothing.
fn bsd_info(pid: Pid) -> Option<ProcBsdInfo> {
    let mut info = std::mem::MaybeUninit::<ProcBsdInfo>::zeroed();
    let size = std::mem::size_of::<ProcBsdInfo>() as c_int;
    // SAFETY: the buffer holds one `struct proc_bsdinfo`, as `size` says.
    let told = unsafe { proc_pidinfo(pid, PROC_PIDTBSDINFO, 0, info.as_mut_ptr().cast(), size) };
    if told != size {
        return None;
    }
    // SAFETY: the kernel filled all of it, and zeroed bytes were valid.
    Some(unsafe { info.assume_init() })
}

/// Whether `pid` was made and runs no program yet: for a moment it is a copy
/// of its parent, in that one's folder.
pub fn only_made(pid: Pid) -> bool {
    /// `PROC_FLAG_EXEC`: it has called exec.
    const EXEC: u32 = 0x4000;
    bsd_info(pid).is_some_and(|info| info.flags & EXEC == 0)
}

/// The same of it, as the rest of Moonship reads it.
pub fn process(pid: Pid) -> Option<Process> {
    let info = bsd_info(pid)?;
    let text = |bytes: &[u8]| String::from_utf8_lossy(&bytes[..bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len())]).into_owned();
    // The longer name, when the process has one; else the command's.
    let name = Some(text(&info.name)).filter(|name| !name.is_empty()).unwrap_or_else(|| text(&info.comm));
    let started = info.start_tvsec.saturating_mul(1_000_000).saturating_add(info.start_tvusec);
    // NODEV, all ones, is no terminal.
    let tty = (info.tdev != u32::MAX && info.tdev != 0).then_some(u64::from(info.tdev));
    // SSTOP, as `ps` reads it for a T.
    let stopped = info.status == 4;
    Some(Process { name, parent: info.ppid as Pid, foreground: info.tpgid as Pid, started, tty, group: info.pgid as Pid, stopped })
}

/// A `struct socket_fdinfo` of a TCP socket, by the offsets of the 64-bit
/// Darwin SDK's: read only when libproc returned the exact layout.
const PROC_PIDFDSOCKETINFO: c_int = 3;
const SOCKET_INFO: usize = 792;

fn tcp_socket(pid: Pid, fd: RawFd) -> Option<[u8; SOCKET_INFO]> {
    const SOCKINFO_TCP: i32 = 2;
    let mut data = [0u8; SOCKET_INFO];
    // SAFETY: this is an output buffer with the advertised byte capacity.
    let told = unsafe { proc_pidfdinfo(pid, fd, PROC_PIDFDSOCKETINFO, data.as_mut_ptr().cast(), SOCKET_INFO as c_int) };
    (told == SOCKET_INFO as c_int && socket_field(&data, 256) == SOCKINFO_TCP).then_some(data)
}

fn socket_field(data: &[u8; SOCKET_INFO], at: usize) -> i32 {
    i32::from_ne_bytes([data[at], data[at + 1], data[at + 2], data[at + 3]])
}

fn socket_listens(data: &[u8; SOCKET_INFO]) -> bool {
    const TSI_S_LISTEN: i32 = 1;
    socket_field(data, 344) == TSI_S_LISTEN
}

/// Generation of one listening TCP socket. The offsets are from the 64-bit
/// Darwin SDK's socket_fdinfo.psi and soi_proto.pri_tcp. Read only when
/// libproc returned the exact layout. Never keep the kernel's socket pointer.
pub fn listener_id(pid: Pid, fd: RawFd, address: std::net::SocketAddr) -> Option<u64> {
    let data = tcp_socket(pid, fd).filter(socket_listens)?;
    if u16::from_be_bytes([data[268], data[269]]) != address.port() {
        return None;
    }
    let ip = match socket_field(&data, 184) {
        2 if address.is_ipv4() => std::net::IpAddr::V4(std::net::Ipv4Addr::from(
            <[u8; 4]>::try_from(&data[324..328]).ok()?,
        )),
        30 if address.is_ipv6() => std::net::IpAddr::V6(std::net::Ipv6Addr::from(
            <[u8; 16]>::try_from(&data[312..328]).ok()?,
        )),
        _ => return None,
    };
    if !ip.is_unspecified() && ip != address.ip() {
        return None;
    }
    let generation = u64::from_ne_bytes(data[272..280].try_into().ok()?);
    (generation != 0).then_some(generation)
}

/// The SHA-256 digest of `data`.
pub fn sha256(data: &[u8]) -> [u8; 32] {
    let mut digest = [0u8; 32];
    let len = u32::try_from(data.len()).expect("less than 4 GiB to digest");
    // SAFETY: `data` holds `len` bytes, and the digest takes its 32.
    unsafe { CC_SHA256(data.as_ptr().cast(), len, digest.as_mut_ptr()) };
    digest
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

/// Every process there is, this user's and others': a list that grows
/// until the kernel's fits in it.
pub fn processes() -> Vec<Pid> {
    let mut pids = vec![0 as Pid; 2048];
    loop {
        // SAFETY: the kernel writes at most `size` bytes of pids to the
        // buffer, and tells how many it wrote.
        let told = unsafe { proc_listallpids(pids.as_mut_ptr().cast(), size_of_val(&pids[..]) as c_int) };
        let count = told.max(0) as usize;
        if count < pids.len() || pids.len() >= 1 << 20 {
            pids.truncate(count);
            break;
        }
        pids.resize(pids.len() * 2, 0);
    }
    pids.retain(|&pid| pid > 0);
    pids
}

/// Whether this Mac is short of memory, as its kernel tells every app: it
/// warns, or the pressure is critical.
pub fn short_of_memory() -> bool {
    let (mut level, mut size) = (0 as c_int, size_of::<c_int>());
    // SAFETY: the name ends with a NUL, and the kernel writes at most `size`
    // bytes, which are `level`'s.
    let told = unsafe { sysctlbyname(c"kern.memorystatus_vm_pressure_level".as_ptr(), (&raw mut level).cast(), &mut size, std::ptr::null_mut(), 0) };
    // 1 is normal, 2 warns, 4 is critical.
    told == 0 && level >= 2
}

/// Whether this Mac goes down. Its kernel says so before it ends the first
/// program, and never takes it back.
pub fn goes_down() -> bool {
    let (mut said, mut size) = (0 as c_int, size_of::<c_int>());
    // SAFETY: as in `short_of_memory`.
    let told = unsafe { sysctlbyname(c"kern.willshutdown".as_ptr(), (&raw mut said).cast(), &mut size, std::ptr::null_mut(), 0) };
    told == 0 && said != 0
}

/// The memory this user's process `pid` takes, in bytes: its footprint, as
/// Activity Monitor tells it. None of one that is gone.
pub fn footprint(pid: Pid) -> u64 {
    // `RUSAGE_INFO_V0`: a `struct rusage_info_v0`, a uuid and ten counts, of
    // which `ri_phys_footprint` is the eighth.
    let mut usage = [0u64; 12];
    // SAFETY: the kernel writes the 96 bytes of that struct, which is what
    // the buffer holds.
    let told = unsafe { proc_pid_rusage(pid, 0, usage.as_mut_ptr().cast()) };
    if told == 0 { usage[9] } else { 0 }
}

/// What a descriptor is of, as the kernel numbers it.
const PROX_FDTYPE_VNODE: u32 = 1;
const PROX_FDTYPE_SOCKET: u32 = 2;
const PROX_FDTYPE_PIPE: u32 = 6;

/// The descriptors this user's process `pid` holds open. Each a `struct
/// proc_fdinfo`: the descriptor, then what kind it is of.
fn descriptors(pid: Pid) -> Vec<[u32; 2]> {
    const PROC_PIDLISTFDS: c_int = 1;
    let mut fds = vec![[0u32; 2]; 256];
    loop {
        // SAFETY: the kernel writes at most the buffer's size to it.
        let told = unsafe { proc_pidinfo(pid, PROC_PIDLISTFDS, 0, fds.as_mut_ptr().cast(), size_of_val(&fds[..]) as c_int) };
        let count = told.max(0) as usize / size_of::<[u32; 2]>();
        // Filled whole, there may be more.
        if count < fds.len() || count >= 1 << 16 {
            fds.truncate(count);
            break;
        }
        fds.resize(count * 2, [0; 2]);
    }
    fds
}

/// The child of this process that holds the end at port `from` of a
/// connection to port `to`, both of 127.0.0.1, of those that `may`: the
/// kernel's word on who connects. macOS tells of a connection only by who has
/// it open, so each socket of theirs is looked at, and nobody else's.
pub fn connects(from: u16, to: u16, may: impl Fn(Pid) -> bool) -> Option<Pid> {
    let port = |data: &[u8; SOCKET_INFO], at: usize| u16::from_be_bytes([data[at], data[at + 1]]);
    let is = |pid: Pid, fd: u32| tcp_socket(pid, fd as RawFd).is_some_and(|data| (port(&data, 268), port(&data, 264)) == (from, to));
    let holds = |pid: &Pid| may(*pid) && descriptors(*pid).iter().rev().any(|&[fd, kind]| kind == PROX_FDTYPE_SOCKET && is(*pid, fd));
    children(std::process::id() as Pid).into_iter().find(holds)
}

/// The file behind a descriptor of process `pid`: its mode, and its path.
fn file_behind(pid: Pid, fd: u32) -> Option<(u16, std::path::PathBuf)> {
    /// A `struct vnode_fdinfowithpath`: its `struct proc_fileinfo`, then a
    /// `struct vnode_info_path`, whose mode comes after the device.
    const PROC_PIDFDVNODEPATHINFO: c_int = 2;
    const FILE_INFO: usize = 24;
    const SIZE: usize = FILE_INFO + WORKING_FOLDER + MAXPATHLEN;
    let mut info = [0u8; SIZE];
    // SAFETY: this is an output buffer with the advertised byte capacity.
    let told = unsafe { proc_pidfdinfo(pid, fd as c_int, PROC_PIDFDVNODEPATHINFO, info.as_mut_ptr().cast(), SIZE as c_int) };
    let path = info.get(FILE_INFO + WORKING_FOLDER..).filter(|_| told == SIZE as c_int)?;
    let path = &path[..path.iter().position(|&b| b == 0)?];
    let mode = u16::from_ne_bytes([info[FILE_INFO + 4], info[FILE_INFO + 5]]);
    Some((mode, std::path::PathBuf::from(std::ffi::OsStr::from_bytes(path))))
}

/// The files this user's process `pid` holds open.
pub fn open_files(pid: Pid) -> Vec<std::path::PathBuf> {
    let files = descriptors(pid).into_iter().filter(|[_, kind]| *kind == PROX_FDTYPE_VNODE);
    files.filter_map(|[fd, _]| file_behind(pid, fd)).map(|(_, path)| path).filter(|path| !path.as_os_str().is_empty()).collect()
}

/// Where the standard input, output and error of this user's process `pid`
/// go, in that order.
pub fn streams(pid: Pid) -> [super::Stream; 3] {
    use super::Stream;
    const KIND: u16 = 0o170_000;
    const PIPE: u16 = 0o010_000;
    const CHARACTERS: u16 = 0o020_000;
    let fds = descriptors(pid);
    [0, 1, 2].map(|fd| match fds.iter().find(|[known, _]| *known == fd) {
        Some([_, PROX_FDTYPE_PIPE | PROX_FDTYPE_SOCKET]) => Stream::Program,
        Some([_, PROX_FDTYPE_VNODE]) => match file_behind(pid, fd) {
            Some((mode, _)) if mode & KIND == PIPE => Stream::Program,
            Some((mode, path)) if mode & KIND == CHARACTERS && path.to_str().is_some_and(|path| path.starts_with("/dev/tty")) => Stream::Terminal,
            _ => Stream::Other,
        },
        _ => Stream::Other,
    })
}

/// Whether this user's process `pid` listens on a port.
pub fn listens(pid: Pid) -> bool {
    let sockets = descriptors(pid).into_iter().filter(|[_, kind]| *kind == PROX_FDTYPE_SOCKET);
    sockets.filter_map(|[fd, _]| tcp_socket(pid, fd as RawFd)).any(|socket| socket_listens(&socket))
}

/// The variable `name` in the environment this user's process `pid` was
/// started with.
pub fn variable(pid: Pid, name: &str) -> Option<std::ffi::OsString> {
    use std::os::unix::ffi::OsStringExt;
    let raw = started_with(pid)?;
    super::variable_in(super::arguments_in(&raw)?.1, name).map(std::ffi::OsString::from_vec)
}

/// All of the environment this user's process `pid` was started with: none
/// where the system does not tell it.
pub fn variables(pid: Pid) -> std::collections::BTreeMap<String, std::ffi::OsString> {
    let raw = started_with(pid);
    raw.as_deref().and_then(super::arguments_in).map(|(_, environment)| super::variables_in(environment)).unwrap_or_default()
}

/// The arguments this user's process `pid` was started with, its own name
/// first.
pub fn arguments(pid: Pid) -> Vec<String> {
    let raw = started_with(pid);
    let told = raw.as_deref().and_then(super::arguments_in).map(|(arguments, _)| arguments).unwrap_or_default();
    told.into_iter().map(|argument| String::from_utf8_lossy(argument).into_owned()).collect()
}

/// What KERN_PROCARGS2 gives of process `pid`.
fn started_with(pid: Pid) -> Option<Vec<u8>> {
    // CTL_KERN, KERN_PROCARGS2.
    let (mut asked, mut size) = ([1, 49, pid], 0usize);
    // SAFETY: with no room given, the kernel writes the size alone; then no
    // more than the size of the buffer it is given.
    unsafe {
        if sysctl(asked.as_mut_ptr(), 3, std::ptr::null_mut(), &mut size, std::ptr::null_mut(), 0) != 0 || size == 0 {
            return None;
        }
        let mut raw = vec![0u8; size];
        if sysctl(asked.as_mut_ptr(), 3, raw.as_mut_ptr().cast(), &mut size, std::ptr::null_mut(), 0) != 0 {
            return None;
        }
        raw.truncate(size);
        Some(raw)
    }
}

/// `struct termios`.
#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Termios {
    c_iflag: c_ulong,
    c_oflag: c_ulong,
    c_cflag: c_ulong,
    c_lflag: c_ulong,
    c_cc: [u8; 20],
    c_ispeed: c_ulong,
    c_ospeed: c_ulong,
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

/// Hears when the ways out of this computer change, as one that comes to a
/// network or wakes in another: its descriptor can be read then.
#[derive(Debug)]
pub struct Network {
    /// The system's, which closes it with the token.
    told: std::mem::ManuallyDrop<File>,
    token: c_int,
}

impl Network {
    pub fn new() -> io::Result<Self> {
        // `kNotifySCNetworkChange`, from `<notify_keys.h>`.
        Self::on(c"com.apple.system.config.network_change")
    }

    fn on(name: &CStr) -> io::Result<Self> {
        let (mut fd, mut token) = (-1, 0);
        // SAFETY: a name that ends, and room for the two numbers it writes.
        let status = unsafe { notify_register_file_descriptor(name.as_ptr(), &mut fd, 0, &mut token) };
        if status != 0 || fd < 0 {
            return Err(io::Error::other(format!("the system tells of no network: {status}")));
        }
        // SAFETY: the descriptor is open for as long as the token holds, and
        // is never closed from here.
        let network = Self { told: std::mem::ManuallyDrop::new(unsafe { File::from_raw_fd(fd) }), token };
        set_nonblocking(fd)?;
        set_cloexec(fd, true)?;
        Ok(network)
    }

    /// Whether it changed since this was last asked. Waits for nothing.
    pub fn changed(&self) -> bool {
        let mut told = [0; 64];
        std::iter::from_fn(|| (&*self.told).read(&mut told).ok().filter(|n| *n > 0)).count() > 0
    }
}

impl AsRawFd for Network {
    fn as_raw_fd(&self) -> RawFd {
        self.told.as_raw_fd()
    }
}

impl Drop for Network {
    fn drop(&mut self) {
        // SAFETY: the token is this one's own, and given back once.
        unsafe { notify_cancel(self.token) };
    }
}

/// As `exec`, and this process answers for itself from then on, and for all
/// that it begins: macOS goes by who does where a program wants the person's
/// folders, the network at home or the microphone. The call is in none of
/// Apple's headers, though Chromium and LLDB make it as well, so it is looked
/// for by its name: where it is not there, this fails.
pub fn exec_for_itself(path: &CStr, argv: &[CString], envp: &[CString]) -> io::Error {
    /// `RTLD_DEFAULT`: whatever is loaded.
    const ANYWHERE: *mut c_void = ptr::without_provenance_mut(usize::MAX - 1);
    /// `POSIX_SPAWN_SETEXEC`: in this process, not in a new one.
    const IN_PLACE: c_short = 0x40;
    // SAFETY: a name that ends, and only looked up.
    let found = unsafe { dlsym(ANYWHERE, c"responsibility_spawnattrs_setdisclaim".as_ptr()) };
    if found.is_null() {
        return io::ErrorKind::Unsupported.into();
    }
    // SAFETY: what Chromium declares it as (base/process/launch_mac.cc).
    let disclaim: unsafe extern "C" fn(*mut *mut c_void, c_int) -> c_int = unsafe { std::mem::transmute(found) };
    let (argv, envp) = (pointers(argv), pointers(envp));
    let mut attributes = ptr::null_mut();
    // SAFETY: the attributes are made before anything is done with them, and
    // given back once; every other pointer is to a NUL-terminated string or
    // an array that ends with NULL, and all of it outlives the calls.
    let failed = unsafe {
        let made = posix_spawnattr_init(&mut attributes);
        if made != 0 {
            return io::Error::from_raw_os_error(made);
        }
        let mut failed = posix_spawnattr_setflags(&mut attributes, IN_PLACE);
        if failed == 0 {
            failed = disclaim(&mut attributes, 1);
        }
        if failed == 0 {
            failed = posix_spawn(ptr::null_mut(), path.as_ptr(), ptr::null(), &attributes, argv.as_ptr(), envp.as_ptr());
        }
        posix_spawnattr_destroy(&mut attributes);
        failed
    };
    io::Error::from_raw_os_error(failed)
}

/// PID of the process that connected this local stream, or that holds the
/// datagram socket it is connected to (sys/un.h).
pub fn peer_pid(fd: RawFd) -> Option<u32> {
    let mut pid: Pid = 0;
    let mut size = size_of::<Pid>() as c_uint;
    // SAFETY: SOL_LOCAL, LOCAL_PEERPID and writable storage for one pid_t.
    let ok = unsafe { getsockopt(fd, 0, 2, (&raw mut pid).cast(), &mut size) };
    (ok == 0 && size as usize == size_of::<Pid>() && pid > 1).then_some(pid as u32)
}

/// `struct auditinfo_addr`, from `<bsm/audit.h>`.
#[repr(C)]
struct AuditInfo {
    auid: u32,
    mask: [u32; 2],
    terminal: [u32; 6],
    session: Pid,
    flags: u64,
}

const _: () = assert!(std::mem::size_of::<AuditInfo>() == 48);

unsafe extern "C" {
    static mach_task_self_: u32;
    fn getaudit_addr(info: *mut AuditInfo, size: c_int) -> c_int;
    fn task_name_for_pid(own: u32, pid: c_int, name: *mut u32) -> c_int;
    fn task_info(task: u32, flavor: u32, told: *mut u32, count: *mut u32) -> c_int;
    fn mach_port_deallocate(own: u32, name: u32) -> c_int;
}

/// The login this process is of, by its number (the audit session's), and
/// whether that is one at a screen of this Mac.
pub fn login() -> Option<(u32, bool)> {
    /// `AU_SESSION_FLAG_HAS_GRAPHIC_ACCESS`.
    const SCREEN: u64 = 0x10;
    let mut info = std::mem::MaybeUninit::<AuditInfo>::zeroed();
    // SAFETY: the buffer holds one `struct auditinfo_addr`, as its size says.
    if unsafe { getaudit_addr(info.as_mut_ptr(), size_of::<AuditInfo>() as c_int) } != 0 {
        return None;
    }
    // SAFETY: the kernel filled it, and zeroed bytes were valid.
    let info = unsafe { info.assume_init() };
    Some((info.session as u32, info.flags & SCREEN != 0))
}

/// The number of the login this user's process `pid` is of, if it runs. It
/// wants no right: the port asked for says what a task is, and holds nothing
/// of it.
pub fn login_of(pid: Pid) -> Option<u32> {
    /// `TASK_AUDIT_TOKEN`: eight numbers, the login's the seventh.
    const AUDIT_TOKEN: u32 = 15;
    let mut task = 0;
    // SAFETY: a name is written to `task`; this task's own port is a number.
    if unsafe { task_name_for_pid(mach_task_self_, pid, &mut task) } != 0 || task == 0 {
        return None;
    }
    let mut token = [0u32; 8];
    let mut count = token.len() as u32;
    // SAFETY: the kernel writes at most `count` numbers to the buffer, and
    // the name is let go of once.
    let told = unsafe {
        let told = task_info(task, AUDIT_TOKEN, token.as_mut_ptr(), &mut count);
        mach_port_deallocate(mach_task_self_, task);
        told
    };
    (told == 0 && count as usize == token.len()).then_some(token[6])
}

/// How a socket address of `len` bytes begins: its length, then its family.
pub(super) fn address_family(family: c_int, len: u8) -> [u8; 2] {
    [len, family as u8]
}

impl Termios {
    pub(super) fn edits_line(&self) -> bool {
        const ICANON: c_ulong = 0x100;
        const ECHO: c_ulong = 0x8;
        const ISIG: c_ulong = 0x80;
        self.c_lflag & (ICANON | ECHO | ISIG) == ISIG
    }

    /// Whether it gives whole lines, and whether it shows what is typed.
    pub(super) fn lines_and_echo(&self) -> (bool, bool) {
        (self.c_lflag & 0x100 != 0, self.c_lflag & 0x8 != 0) // ICANON, ECHO
    }

    pub(super) fn keep_editor_flags(&mut self, saved: &Self) {
        self.c_oflag = saved.c_oflag;
    }
}

#[repr(C)]
struct Passwd {
    name: *mut c_char,
    password: *mut c_char,
    uid: u32,
    gid: u32,
    change: i64,
    class: *mut c_char,
    gecos: *mut c_char,
    dir: *mut c_char,
    shell: *mut c_char,
    expire: i64,
}

unsafe extern "C" {
    fn getpwuid_r(uid: u32, entry: *mut Passwd, buffer: *mut c_char, size: usize, found: *mut *mut Passwd) -> c_int;
    fn confstr(name: c_int, buffer: *mut c_char, size: usize) -> usize;
}

/// The home folder of the account `uid` as the system keeps it, where there is
/// such an account.
pub fn home_of(uid: u32) -> Option<std::path::PathBuf> {
    let mut entry = std::mem::MaybeUninit::<Passwd>::zeroed();
    let mut buffer = vec![0 as c_char; 16 * 1024];
    let mut found: *mut Passwd = std::ptr::null_mut();
    // SAFETY: an entry and a buffer of the size given, both alive for the call.
    let code = unsafe { getpwuid_r(uid, entry.as_mut_ptr(), buffer.as_mut_ptr(), buffer.len(), &mut found) };
    if code != 0 || found.is_null() {
        return None;
    }
    // SAFETY: `found` is the entry, filled; its folder points into `buffer` or is null.
    let dir = unsafe { (*found).dir };
    if dir.is_null() {
        return None;
    }
    // SAFETY: a string the call ended with a nul inside `buffer`.
    let dir = unsafe { CStr::from_ptr(dir) };
    Some(std::path::PathBuf::from(OsStr::from_bytes(dir.to_bytes())))
}

/// The temporary folder of this account as the system keeps it, whatever
/// TMPDIR says.
pub fn account_temp() -> Option<std::path::PathBuf> {
    const DARWIN_USER_TEMP_DIR: c_int = 65537;
    let mut buffer = vec![0 as c_char; 1024];
    // SAFETY: a buffer of the size given.
    let size = unsafe { confstr(DARWIN_USER_TEMP_DIR, buffer.as_mut_ptr(), buffer.len()) };
    if size == 0 || size > buffer.len() {
        return None;
    }
    // SAFETY: confstr ended the string with a nul inside `buffer`.
    let dir = unsafe { CStr::from_ptr(buffer.as_ptr()) };
    Some(std::path::PathBuf::from(OsStr::from_bytes(dir.to_bytes())))
}

#[link(name = "Security", kind = "framework")]
unsafe extern "C" {
    fn SecKeychainFindGenericPassword(
        keychain: *const c_void,
        service_length: u32,
        service: *const u8,
        account_length: u32,
        account: *const u8,
        password_length: *mut u32,
        password: *mut *mut c_void,
        item: *mut *mut c_void,
    ) -> i32;
    fn SecKeychainItemFreeContent(attributes: *mut c_void, data: *mut c_void) -> i32;
}

/// The password of a generic item of the person's keychains, by its
/// service and account, or the status the keychain answered. The system
/// asks the person first, naming Moonship, and this waits for their answer:
/// never call it on the window's thread.
pub fn keychain_password(service: &str, account: &str) -> Result<Vec<u8>, i32> {
    let mut length = 0u32;
    let mut data: *mut c_void = ptr::null_mut();
    // SAFETY: the names are read for their lengths only; the password the
    // call gives is copied, then given back once.
    let status = unsafe {
        SecKeychainFindGenericPassword(
            ptr::null(),
            service.len() as u32,
            service.as_ptr(),
            account.len() as u32,
            account.as_ptr(),
            &mut length,
            &mut data,
            ptr::null_mut(),
        )
    };
    if status != 0 || data.is_null() {
        return Err(if status == 0 { -25300 } else { status });
    }
    // SAFETY: the keychain gave `length` bytes at `data`.
    let password = unsafe { std::slice::from_raw_parts(data.cast::<u8>(), length as usize) }.to_vec();
    // SAFETY: given back as the keychain asks.
    unsafe { SecKeychainItemFreeContent(ptr::null_mut(), data) };
    Ok(password)
}

/// Makes `to` a clone of the folder `from`, every file in it sharing its
/// blocks until either side changes them: one call for the whole tree, on
/// APFS (sys/clonefile.h). `to` must not be there.
pub fn clone_tree(from: &std::path::Path, to: &std::path::Path) -> io::Result<()> {
    unsafe extern "C" {
        fn clonefile(src: *const c_char, dst: *const c_char, flags: u32) -> c_int;
    }
    const CLONE_NOFOLLOW: u32 = 1;
    let src = CString::new(from.as_os_str().as_bytes()).map_err(io::Error::other)?;
    let dst = CString::new(to.as_os_str().as_bytes()).map_err(io::Error::other)?;
    // SAFETY: both names end in NUL; clonefile refuses a `to` that is there.
    check(unsafe { clonefile(src.as_ptr(), dst.as_ptr(), CLONE_NOFOLLOW) }).map(drop)
}

/// Has two paths change places in one step, whatever they are: each is there
/// all the time, as the one or as the other, also where this process ends in
/// the middle (sys/stdio.h). Both on one disk, which has to know how: APFS does.
pub fn exchange_paths(a: &std::path::Path, b: &std::path::Path) -> io::Result<()> {
    unsafe extern "C" {
        fn renamex_np(from: *const c_char, to: *const c_char, flags: u32) -> c_int;
    }
    const RENAME_SWAP: u32 = 2;
    let a = CString::new(a.as_os_str().as_bytes()).map_err(io::Error::other)?;
    let b = CString::new(b.as_os_str().as_bytes()).map_err(io::Error::other)?;
    // SAFETY: both names end in NUL and outlive the call.
    check(unsafe { renamex_np(a.as_ptr(), b.as_ptr(), RENAME_SWAP) }).map(drop)
}

/// Whether `path` is on APFS, where a folder is cloned (sys/mount.h).
pub fn copies_cheaply(path: &std::path::Path) -> bool {
    #[repr(C)]
    struct Statfs {
        bsize: u32,
        iosize: i32,
        blocks: u64,
        bfree: u64,
        bavail: u64,
        files: u64,
        ffree: u64,
        fsid: [i32; 2],
        owner: u32,
        kind: u32,
        flags: u32,
        subtype: u32,
        typename: [u8; 16],
        mntonname: [u8; 1024],
        mntfromname: [u8; 1024],
        flags_ext: u32,
        reserved: [u32; 7],
    }
    unsafe extern "C" {
        #[cfg_attr(target_arch = "x86_64", link_name = "statfs$INODE64")]
        fn statfs(path: *const c_char, buf: *mut Statfs) -> c_int;
    }
    let Ok(name) = CString::new(path.as_os_str().as_bytes()) else { return false };
    let mut buf = std::mem::MaybeUninit::<Statfs>::zeroed();
    // SAFETY: the name ends in NUL and the buffer is laid out as the system's.
    if unsafe { statfs(name.as_ptr(), buf.as_mut_ptr()) } != 0 {
        return false;
    }
    // SAFETY: statfs filled it.
    let buf = unsafe { buf.assume_init() };
    buf.typename.starts_with(b"apfs\0")
}

#[test]
fn a_change_that_the_system_posts_is_heard_once_and_never_waited_for() {
    // A name of the test's own: the network's is the whole computer's.
    let name = std::ffi::CString::new(format!("com.bgnresearch.moonship.test.{}", std::process::id())).unwrap();
    let network = Network::on(&name).unwrap();
    assert!(!network.changed());
    let events = Kqueue::new().unwrap();
    events.change(network.as_raw_fd() as usize, EVFILT_READ, EV_ADD, 0).unwrap();
    let post = || assert!(std::process::Command::new("/usr/bin/notifyutil").args(["-p", name.to_str().unwrap()]).status().unwrap().success());
    (0..2).for_each(|_| post());
    let mut ready = [Kevent { ident: 0, filter: 0, flags: 0, fflags: 0, data: 0, udata: 0 }];
    assert_eq!(events.wait(&mut ready, Some(Duration::from_secs(5))).unwrap(), 1);
    std::thread::sleep(Duration::from_millis(100));
    assert!(network.changed() && !network.changed());
}
