//! Darwin process metadata, socket credentials and event delivery.
use super::*;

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
    fn proc_listpgrppids(group: Pid, buffer: *mut c_void, size: c_int) -> c_int;
    fn proc_listchildpids(pid: Pid, buffer: *mut c_void, size: c_int) -> c_int;
    fn proc_listallpids(buffer: *mut c_void, size: c_int) -> c_int;
    fn proc_pidpath(pid: c_int, buffer: *mut c_void, size: u32) -> c_int;
    fn proc_pidfdinfo(pid: c_int, fd: c_int, flavor: c_int, buffer: *mut c_void, size: c_int) -> c_int;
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

pub fn shell_alone(shell: Pid) -> bool {
    let mut pids = [0 as Pid; 2];
    // SAFETY: at most two PIDs can be written to this buffer of two.
    let count = unsafe { proc_listpgrppids(shell, pids.as_mut_ptr().cast(), size_of_val(&pids) as c_int) };
    count == 1 && pids[0] == shell
}

use std::os::unix::ffi::OsStrExt;

/// The file of the program process `pid` runs, as the kernel knows it.
pub fn program_path(pid: Pid) -> Option<std::path::PathBuf> {
    let mut path = [0u8; 4096];
    // SAFETY: the kernel writes at most `size` bytes to the buffer.
    let told = unsafe { proc_pidpath(pid, path.as_mut_ptr().cast(), path.len() as u32) };
    let bytes = path.get(..usize::try_from(told).ok().filter(|&n| n > 0)?)?;
    Some(std::path::PathBuf::from(std::ffi::OsStr::from_bytes(bytes)))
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
    // NODEV, all ones, is no terminal.
    let tty = (info.tdev != u32::MAX && info.tdev != 0).then_some(u64::from(info.tdev));
    // SSTOP, as `ps` reads it for a T.
    let stopped = info.status == 4;
    Some(Process { name, parent: info.ppid as Pid, foreground: info.tpgid as Pid, started, tty, group: info.pgid as Pid, stopped })
}

/// Generation of one listening TCP socket. The offsets are from the 64-bit
/// Darwin SDK's socket_fdinfo.psi and soi_proto.pri_tcp. Read only when
/// libproc returned the exact layout. Never keep the kernel's socket pointer.
pub fn listener_id(pid: Pid, fd: RawFd, address: std::net::SocketAddr) -> Option<u64> {
    const PROC_PIDFDSOCKETINFO: c_int = 3;
    const SOCKINFO_TCP: i32 = 2;
    const TSI_S_LISTEN: i32 = 1;
    const SIZE: usize = 792;
    let mut data = [0u8; SIZE];
    // SAFETY: this is an output buffer with the advertised byte capacity.
    let n = unsafe {
        proc_pidfdinfo(
            pid,
            fd,
            PROC_PIDFDSOCKETINFO,
            data.as_mut_ptr().cast(),
            SIZE as c_int,
        )
    };
    if n != SIZE as c_int {
        return None;
    }
    let field = |at: usize| i32::from_ne_bytes(data[at..at + 4].try_into().unwrap());
    if field(256) != SOCKINFO_TCP
        || field(344) != TSI_S_LISTEN
        || u16::from_be_bytes([data[268], data[269]]) != address.port()
    {
        return None;
    }
    let ip = match field(184) {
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

/// The files this user's process `pid` holds open.
pub fn open_files(pid: Pid) -> Vec<std::path::PathBuf> {
    const PROC_PIDLISTFDS: c_int = 1;
    /// A `struct vnode_fdinfowithpath`: its `struct proc_fileinfo`, then a
    /// `struct vnode_info_path`.
    const PROC_PIDFDVNODEPATHINFO: c_int = 2;
    const FILE_INFO: usize = 24;
    const SIZE: usize = FILE_INFO + WORKING_FOLDER + MAXPATHLEN;
    const PROX_FDTYPE_VNODE: u32 = 1;
    // Each a `struct proc_fdinfo`: the descriptor, then what kind it is of.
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
    let path = |fd: u32| {
        let mut info = [0u8; SIZE];
        // SAFETY: this is an output buffer with the advertised byte capacity.
        let told = unsafe { proc_pidfdinfo(pid, fd as c_int, PROC_PIDFDVNODEPATHINFO, info.as_mut_ptr().cast(), SIZE as c_int) };
        let path = info.get(FILE_INFO + WORKING_FOLDER..).filter(|_| told == SIZE as c_int)?;
        let path = &path[..path.iter().position(|&b| b == 0)?];
        (!path.is_empty()).then(|| std::path::PathBuf::from(std::ffi::OsStr::from_bytes(path)))
    };
    fds.iter().filter(|[_, kind]| *kind == PROX_FDTYPE_VNODE).filter_map(|[fd, _]| path(*fd)).collect()
}

/// The variable `name` in the environment this user's process `pid` was
/// started with.
pub fn variable(pid: Pid, name: &str) -> Option<std::ffi::OsString> {
    use std::os::unix::ffi::OsStringExt;
    let raw = started_with(pid)?;
    super::variable_in(arguments_in(&raw)?.1, name).map(std::ffi::OsString::from_vec)
}

/// The arguments this user's process `pid` was started with, its own name
/// first.
pub fn arguments(pid: Pid) -> Vec<String> {
    let raw = started_with(pid);
    let told = raw.as_deref().and_then(arguments_in).map(|(arguments, _)| arguments).unwrap_or_default();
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

/// The arguments in what KERN_PROCARGS2 gives, and where the environment
/// begins: it is the count of arguments, the program's path and the NULs that
/// fill it up, the arguments, then the variables.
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
    Some((arguments, rest))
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

/// PID of the process that connected this local stream (sys/un.h).
pub fn peer_pid(fd: RawFd) -> Option<u32> {
    let mut pid: Pid = 0;
    let mut size = size_of::<Pid>() as c_uint;
    // SAFETY: SOL_LOCAL, LOCAL_PEERPID and writable storage for one pid_t.
    let ok = unsafe { getsockopt(fd, 0, 2, (&raw mut pid).cast(), &mut size) };
    (ok == 0 && size as usize == size_of::<Pid>() && pid > 1).then_some(pid as u32)
}

impl Termios {
    pub(super) fn edits_line(&self) -> bool {
        const ICANON: c_ulong = 0x100;
        const ECHO: c_ulong = 0x8;
        const ISIG: c_ulong = 0x80;
        self.c_lflag & (ICANON | ECHO | ISIG) == ISIG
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

/// The home folder of this account as the system keeps it, whatever HOME
/// says.
pub fn account_home() -> Option<std::path::PathBuf> {
    let mut entry = std::mem::MaybeUninit::<Passwd>::zeroed();
    let mut buffer = vec![0 as c_char; 16 * 1024];
    let mut found: *mut Passwd = std::ptr::null_mut();
    // SAFETY: an entry and a buffer of the size given, both alive for the call.
    let code = unsafe { getpwuid_r(uid(), entry.as_mut_ptr(), buffer.as_mut_ptr(), buffer.len(), &mut found) };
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
    fn SecKeychainAddGenericPassword(
        keychain: *const c_void,
        service_length: u32,
        service: *const u8,
        account_length: u32,
        account: *const u8,
        password_length: u32,
        password: *const c_void,
        item: *mut *mut c_void,
    ) -> i32;
    fn SecKeychainItemModifyAttributesAndData(item: *mut c_void, attributes: *const c_void, length: u32, data: *const c_void) -> i32;
    fn SecKeychainItemDelete(item: *mut c_void) -> i32;
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFRelease(object: *const c_void);
}

/// The item of the person's keychains of `service` and `account`, which the
/// caller gives back with `CFRelease`; or the status the keychain answered.
fn keychain_item(service: &str, account: &str) -> Result<*mut c_void, i32> {
    let mut item: *mut c_void = ptr::null_mut();
    // SAFETY: the names are read for their lengths only; no password is asked for.
    let status = unsafe {
        SecKeychainFindGenericPassword(ptr::null(), service.len() as u32, service.as_ptr(), account.len() as u32, account.as_ptr(), ptr::null_mut(), ptr::null_mut(), &mut item)
    };
    if status != 0 || item.is_null() {
        return Err(if status == 0 { -25300 } else { status });
    }
    Ok(item)
}

/// Keeps `password` as the generic item of `service` and `account` in the
/// person's default keychain, in place of the one there was. Waits as
/// `keychain_password` does: never on the window's thread.
pub fn keychain_put(service: &str, account: &str, password: &[u8]) -> Result<(), i32> {
    let length = u32::try_from(password.len()).map_err(|_| -50)?;
    match keychain_item(service, account) {
        Ok(item) => {
            // SAFETY: an item the keychain gave, and bytes alive for the call.
            let status = unsafe { SecKeychainItemModifyAttributesAndData(item, ptr::null(), length, password.as_ptr().cast()) };
            // SAFETY: given back once.
            unsafe { CFRelease(item) };
            if status == 0 { Ok(()) } else { Err(status) }
        }
        Err(-25300) => {
            // SAFETY: the names and the password are read for their lengths only.
            let status = unsafe {
                SecKeychainAddGenericPassword(ptr::null(), service.len() as u32, service.as_ptr(), account.len() as u32, account.as_ptr(), length, password.as_ptr().cast(), ptr::null_mut())
            };
            if status == 0 { Ok(()) } else { Err(status) }
        }
        Err(status) => Err(status),
    }
}

/// Takes the generic item of `service` and `account` out of the person's
/// keychains; one that is not there is no failure.
pub fn keychain_delete(service: &str, account: &str) -> Result<(), i32> {
    match keychain_item(service, account) {
        Ok(item) => {
            // SAFETY: an item the keychain gave, given back once after.
            let status = unsafe { SecKeychainItemDelete(item) };
            // SAFETY: as above.
            unsafe { CFRelease(item) };
            if status == 0 { Ok(()) } else { Err(status) }
        }
        Err(-25300) => Ok(()),
        Err(status) => Err(status),
    }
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
