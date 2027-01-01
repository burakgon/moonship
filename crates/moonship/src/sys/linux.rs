//! Linux x86-64 and arm64. Keep kernel handles for exactly the lifetime of
//! a watch. The Keeper and Core reconstruct them on the far side of exec.
use super::*;
use std::cell::RefCell;
use std::collections::HashMap;
use std::io::Read;
use std::time::Instant;

type Value = Option<std::ffi::OsString>;

/// The variables that GTK reads and that are set here for this program
/// alone, each with what the person had there: what Moonship starts for
/// them gets that again.
static DESKTOP: std::sync::OnceLock<Vec<(&'static str, Value)>> = std::sync::OnceLock::new();

/// Tells GTK how to draw. `minor` is its version, 4.MINOR.
pub fn prepare_desktop(minor: Option<u32>) {
    let had: Vec<_> = ["GDK_DEBUG", "GSK_RENDERER"].map(|name| (name, std::env::var_os(name))).into();
    let set = desktop(&had[0].1, &had[1].1, minor);
    if DESKTOP.set(had).is_ok() {
        for (name, value) in set {
            // SAFETY: called only by main before any GTK call, thread or Bridge.
            unsafe {
                std::env::set_var(name, value);
            }
        }
    }
}

fn desktop(debug: &Value, renderer: &Value, minor: Option<u32>) -> Vec<(&'static str, std::ffi::OsString)> {
    let mut set = Vec::new();
    // GTK chooses the display's shared GL API at initialization, before
    // individual GL areas can select one. Since 4.14 it prefers GLES on
    // Wayland. Our grid shader and the GL area use desktop GL 3.3.
    let mut flags = debug.clone().unwrap_or_default();
    if !flags.to_string_lossy().split([',', ':', ' ']).any(|item| item == "gl-prefer-gl") {
        if !flags.is_empty() {
            flags.push(",");
        }
        flags.push("gl-prefer-gl");
        set.push(("GDK_DEBUG", flags));
    }
    // The whole window is one picture that Moonship draws with OpenGL. GTK
    // puts it on the screen by Vulkan on Wayland since 4.16, and where that
    // cannot take a picture of OpenGL (NVIDIA's driver), each frame went
    // through the computer's memory: four a second at 4K, not sixty. Its own
    // OpenGL takes the picture as it is, everywhere. That bears the name
    // "gl" since 4.20, a name that was an older one's before.
    if let Some(minor) = minor
        && renderer.as_ref().is_none_or(|renderer| renderer.is_empty())
    {
        set.push(("GSK_RENDERER", if minor >= 20 { "gl" } else { "ngl" }.into()));
    }
    set
}

pub fn restore_desktop_env(command: &mut std::process::Command) {
    for (name, value) in DESKTOP.get().into_iter().flatten() {
        match value {
            Some(value) => command.env(name, value),
            None => command.env_remove(name),
        };
    }
}
pub fn shell_desktop_env(env: &mut Vec<String>) {
    as_it_was(env, DESKTOP.get().map_or(&[], |had| had));
}
fn as_it_was(env: &mut Vec<String>, had: &[(&str, Value)]) {
    env.retain(|line| !had.iter().any(|(name, _)| line.strip_prefix(name).is_some_and(|rest| rest.starts_with('='))));
    env.extend(had.iter().filter_map(|(name, value)| Some(format!("{name}={}", value.as_ref()?.to_string_lossy()))));
}

pub const O_EVTONLY: i32 = 0x20_0000; // O_PATH
pub const SIGCONT: c_int = 18;
pub(super) const O_NONBLOCK: c_int = 0x800;
pub(super) const O_NOCTTY: c_int = 0x100;
pub(super) const TIOCSWINSZ: c_ulong = 0x5414;
pub(super) const TIOCGWINSZ: c_ulong = 0x5413;
pub(super) const TIOCSCTTY: c_ulong = 0x540e;
pub(super) const SIG_SETMASK: c_int = 2;
pub(super) const NSIG: c_int = 65;
pub(super) const MAP_ANON: c_int = 0x20;
pub(super) const AF_INET6: c_int = 10;
pub(super) const IPV6_V6ONLY: c_int = 26;
const CLOEXEC: i32 = 0x80000;

#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Termios {
    flags: [u32; 4],
    line: u8,
    cc: [u8; 32],
    speed: [u32; 2],
}

// Linux packs epoll_event only on x86.
#[cfg_attr(target_arch = "x86_64", repr(C, packed))]
#[cfg_attr(not(target_arch = "x86_64"), repr(C))]
#[derive(Clone, Copy, Default)]
struct Ready {
    events: u32,
    token: u64,
}

unsafe extern "C" {
    fn epoll_create1(flags: i32) -> i32;
    fn epoll_ctl(ep: i32, op: i32, fd: i32, event: *mut Ready) -> i32;
    fn epoll_wait(ep: i32, events: *mut Ready, max: i32, timeout: i32) -> i32;
    fn syscall(number: i64, ...) -> i64;
    fn signalfd(fd: i32, mask: *const u32, flags: i32) -> i32;
    fn inotify_init1(flags: i32) -> i32;
    fn inotify_add_watch(fd: i32, path: *const c_char, mask: u32) -> i32;
    fn inotify_rm_watch(fd: i32, wd: i32) -> i32;
    fn sysconf(name: i32) -> i64;
    fn getpgid(pid: Pid) -> Pid;
}

/// A follower wants the newest Facts, even when its consumer stalls.
/// Linux's default Unix send buffer can queue hundreds of obsolete titles.
pub fn follower_buffer(fd: RawFd) {
    let bytes: i32 = 4096;
    // SAFETY: SOL_SOCKET, SO_SNDBUF and a pointer to one integer.
    unsafe {
        setsockopt(fd, 1, 7, (&raw const bytes).cast(), size_of::<i32>() as u32);
    }
}

pub fn peer_pid(fd: RawFd) -> Option<u32> {
    // struct ucred is pid_t, uid_t, gid_t.
    let mut cred = [0u32; 3];
    let mut len = size_of_val(&cred) as u32;
    // SAFETY: SOL_SOCKET, SO_PEERCRED and room for a complete ucred.
    let ok = unsafe { getsockopt(fd, 1, 17, cred.as_mut_ptr().cast(), &mut len) };
    (ok == 0 && len == 12 && cred[1] == uid() && cred[0] > 1).then_some(cred[0])
}

/// Hears when the ways out of this computer change, as one that comes to a
/// network or wakes in another: its descriptor can be read then.
#[derive(Debug)]
pub struct Network(File);

impl Network {
    pub fn new() -> io::Result<Self> {
        const AF_NETLINK: u16 = 16;
        const SOCK_RAW: c_int = 3;
        const ROUTE: c_int = 0;
        // Of the ways alone (RTMGRP_IPV4_ROUTE, RTMGRP_IPV6_ROUTE): of links
        // and addresses it tells the same again every few minutes.
        const WAYS: u32 = 0x40 | 0x400;
        // SAFETY: socket returns a fresh descriptor or -1.
        let file = File::from(owned(unsafe { socket(AF_NETLINK.into(), SOCK_RAW | CLOEXEC | O_NONBLOCK, ROUTE) })?);
        // struct sockaddr_nl { u16 family; u16 pad; u32 pid; u32 groups; }
        let address = [u32::from_ne_bytes(if cfg!(target_endian = "little") { [16, 0, 0, 0] } else { [0, 16, 0, 0] }), 0, WAYS];
        // SAFETY: a whole sockaddr_nl, which the kernel copies.
        check(unsafe { bind(file.as_raw_fd(), address.as_ptr().cast(), size_of_val(&address) as c_uint) })?;
        Ok(Self(file))
    }

    /// Whether it changed since this was last asked. Waits for nothing.
    pub fn changed(&self) -> bool {
        // What is not read whole is let go: only that there was something is
        // wanted, and more than was held is an error, and says so too.
        let mut told = [0; 512];
        let mut changed = false;
        loop {
            match (&self.0).read(&mut told) {
                Ok(1..) => changed = true,
                Err(e) if e.kind() != io::ErrorKind::WouldBlock && !changed => changed = true,
                _ => return changed,
            }
        }
    }
}

impl AsRawFd for Network {
    fn as_raw_fd(&self) -> RawFd {
        self.0.as_raw_fd()
    }
}

/// No login of a person's is told from another here: a program keeps its
/// account and its keys when its person logs out.
pub fn login() -> Option<(u32, bool)> {
    None
}

pub fn login_of(_pid: Pid) -> Option<u32> {
    None
}

/// How a socket address begins: with its family alone.
pub(super) fn address_family(family: c_int, _len: u8) -> [u8; 2] {
    (family as u16).to_ne_bytes()
}

/// Only invoked for a specific LISTEN socket lsof reported for our UID.
/// Linux assigns a new sockfs inode when the process reuses a descriptor.
pub fn listener_id(pid: Pid, fd: RawFd, _address: std::net::SocketAddr) -> Option<u64> {
    let path = std::fs::read_link(format!("/proc/{pid}/fd/{fd}")).ok()?;
    path.to_str()?
        .strip_prefix("socket:[")?
        .strip_suffix(']')?
        .parse()
        .ok()
}

/// Every process there is, as /proc lists them.
pub fn processes() -> Vec<Pid> {
    let Ok(entries) = std::fs::read_dir("/proc") else { return Vec::new() };
    entries.flatten().filter_map(|entry| entry.file_name().to_str()?.parse().ok()).filter(|&pid: &Pid| pid > 0).collect()
}

/// Whether this computer is short of memory: programs wait for it, as the
/// kernel's own account of that says where it keeps one, or little of it can
/// still be given.
pub fn short_of_memory() -> bool {
    let read = |path: &str| std::fs::read_to_string(path).unwrap_or_default();
    scarce(&read("/proc/meminfo"), &read("/proc/pressure/memory"))
}

/// That, of `/proc/meminfo` and `/proc/pressure/memory`: under a tenth is
/// left, or some program waited a tenth of the last minute.
fn scarce(info: &str, pressure: &str) -> bool {
    let told = |name: &str| info.lines().find_map(|line| line.strip_prefix(name))?.split_whitespace().next()?.parse::<u64>().ok();
    let little = told("MemTotal:").zip(told("MemAvailable:")).is_some_and(|(all, left)| left < all / 10);
    let waits = pressure.lines().find_map(|line| line.strip_prefix("some ")).and_then(|line| line.split_whitespace().find_map(|part| part.strip_prefix("avg60=")?.parse::<f64>().ok()));
    little || waits.is_some_and(|share| share >= 10.0)
}

/// Linux tells every program at once that it goes down, this one among them: it
/// ends by that, and need not ask.
pub fn goes_down() -> bool {
    false
}

/// The memory this user's process `pid` takes, in bytes, with its share of
/// what it has in common with others; where the kernel does not tell that,
/// what is its alone. None of one that is gone.
pub fn footprint(pid: Pid) -> u64 {
    let told = |file: &str, name: &str| {
        let text = std::fs::read_to_string(format!("/proc/{pid}/{file}")).ok()?;
        text.lines().find_map(|line| line.strip_prefix(name))?.split_whitespace().next()?.parse::<u64>().ok()
    };
    told("smaps_rollup", "Pss:").or_else(|| told("status", "RssAnon:")).unwrap_or(0) << 10
}

/// The files this user's process `pid` holds open.
pub fn open_files(pid: Pid) -> Vec<std::path::PathBuf> {
    let Ok(fds) = std::fs::read_dir(format!("/proc/{pid}/fd")) else { return Vec::new() };
    // A socket or a pipe is named by its number, not by a path.
    fds.flatten().filter_map(|fd| std::fs::read_link(fd.path()).ok()).filter(|path| path.is_absolute()).collect()
}

/// Where the standard input, output and error of this user's process `pid`
/// go, in that order.
pub fn streams(pid: Pid) -> [super::Stream; 3] {
    use super::Stream;
    use std::os::unix::fs::{FileTypeExt, MetadataExt};
    [0, 1, 2].map(|fd| {
        let Ok(meta) = std::fs::metadata(format!("/proc/{pid}/fd/{fd}")) else { return Stream::Other };
        let kind = meta.file_type();
        // A console, /dev/tty, or one of what a window or ssh drives.
        let terminal = || matches!(meta.rdev() >> 8 & 0xfff, 4 | 5 | 136..=143);
        match () {
            () if kind.is_fifo() || kind.is_socket() => Stream::Program,
            () if kind.is_char_device() && terminal() => Stream::Terminal,
            () => Stream::Other,
        }
    })
}

/// Whether this user's process `pid` listens on a port.
pub fn listens(pid: Pid) -> bool {
    let Ok(fds) = std::fs::read_dir(format!("/proc/{pid}/fd")) else { return false };
    let mut sockets = fds.flatten().filter_map(|fd| Some(std::fs::read_link(fd.path()).ok()?.to_str()?.strip_prefix("socket:[")?.strip_suffix(']')?.to_owned())).peekable();
    if sockets.peek().is_none() {
        return false;
    }
    // Of its own network, which may be another than ours. The fourth of each
    // row is how the socket stands, 0A where it listens; the tenth its number.
    let rows = ["tcp", "tcp6"].map(|table| std::fs::read_to_string(format!("/proc/{pid}/net/{table}")).unwrap_or_default());
    let listening: std::collections::HashSet<&str> = rows.iter().flat_map(|rows| rows.lines()).filter_map(|row| {
        let mut words = row.split_ascii_whitespace();
        words.nth(3).filter(|state| *state == "0A")?;
        words.nth(5)
    }).collect();
    sockets.any(|socket| listening.contains(socket.as_str()))
}

/// The child of this process that holds the end at port `from` of a
/// connection to port `to`, both of 127.0.0.1, of those that `may`: the
/// kernel's word on who connects.
pub fn connects(from: u16, to: u16, may: impl Fn(Pid) -> bool) -> Option<Pid> {
    let ends = [from, to].map(|port| format!("0100007F:{port:04X}"));
    let table = std::fs::read_to_string("/proc/net/tcp").ok()?;
    let row = table.lines().find(|row| row.split_ascii_whitespace().skip(1).take(2).eq(ends.iter().map(String::as_str)))?;
    let socket = format!("socket:[{}]", row.split_ascii_whitespace().nth(9)?);
    let holds = |pid: &Pid| {
        let fds = std::fs::read_dir(format!("/proc/{pid}/fd")).into_iter().flatten().flatten();
        may(*pid) && fds.into_iter().any(|fd| std::fs::read_link(fd.path()).is_ok_and(|path| path.as_os_str() == socket.as_str()))
    };
    children(std::process::id() as Pid).into_iter().find(holds)
}

/// The variable `name` in the environment this user's process `pid` was
/// started with.
pub fn variable(pid: Pid, name: &str) -> Option<std::ffi::OsString> {
    use std::os::unix::ffi::OsStringExt;
    let raw = std::fs::read(format!("/proc/{pid}/environ")).ok()?;
    super::variable_in(&raw, name).map(std::ffi::OsString::from_vec)
}

/// All of the environment this user's process `pid` was started with: none
/// where the system does not tell it.
pub fn variables(pid: Pid) -> std::collections::BTreeMap<String, std::ffi::OsString> {
    super::variables_in(&std::fs::read(format!("/proc/{pid}/environ")).unwrap_or_default())
}

/// The arguments this user's process `pid` was started with, its own name
/// first.
pub fn arguments(pid: Pid) -> Vec<String> {
    let raw = std::fs::read(format!("/proc/{pid}/cmdline")).unwrap_or_default();
    let told = raw.strip_suffix(b"\0").unwrap_or(&raw);
    if told.is_empty() { Vec::new() } else { told.split(|&b| b == 0).map(|argument| String::from_utf8_lossy(argument).into_owned()).collect() }
}

pub fn folder(pid: Pid) -> Option<String> {
    std::fs::read_link(format!("/proc/{pid}/cwd"))
        .ok()?
        .into_os_string()
        .into_string()
        .ok()
        .map(|path| {
            // procfs appends this marker after unlink. Display the
            // original name, but never follow an unrelated location.
            if let Some(old) = path.strip_suffix(" (deleted)")
                && !std::path::Path::new(&path).exists()
            {
                return old.to_string();
            }
            path
        })
}

/// Whether `pid` was made and runs no program yet: for a moment it is a copy
/// of its parent, in that one's folder.
pub fn only_made(pid: Pid) -> bool {
    // PF_FORKNOEXEC, in field 9. The name before it may hold anything.
    let raw = std::fs::read(format!("/proc/{pid}/stat")).unwrap_or_default();
    let stat = String::from_utf8_lossy(&raw);
    let flags = stat.rsplit_once(") ").and_then(|(_, fields)| fields.split_ascii_whitespace().nth(6)?.parse::<u64>().ok());
    flags.is_some_and(|flags| flags & 0x40 != 0)
}

/// Only an explicit Clear asks about the shell's direct children. Do
/// not walk all of /proc. Skip the redraw if the list is unavailable or
/// unusually large. Background jobs with their own group are harmless.
pub fn shell_alone(shell: Pid) -> bool {
    let Ok(file) = File::open(format!("/proc/{shell}/task/{shell}/children")) else { return false };
    let mut children = String::new();
    if file.take(512).read_to_string(&mut children).is_err() || children.len() == 512 {
        return false;
    }
    children.split_ascii_whitespace().all(|pid| {
        let Ok(pid) = pid.parse::<Pid>() else { return false };
        // SAFETY: getpgid takes only a process ID.
        let group = unsafe { getpgid(pid) };
        group > 0 && group != shell
    })
}

/// The file of the program process `pid` runs, as the kernel knows it: with
/// " (deleted)" after it once an update replaced the file.
pub fn program_path(pid: Pid) -> Option<std::path::PathBuf> {
    std::fs::read_link(format!("/proc/{pid}/exe")).ok()
}

/// The processes whose parent is `pid`, as the kernel lists them for each
/// of its threads.
pub fn children(pid: Pid) -> Vec<Pid> {
    let Ok(tasks) = std::fs::read_dir(format!("/proc/{pid}/task")) else { return Vec::new() };
    tasks
        .flatten()
        .filter_map(|task| std::fs::read_to_string(task.path().join("children")).ok())
        .flat_map(|list| list.split_whitespace().filter_map(|p| p.parse().ok()).collect::<Vec<Pid>>())
        .collect()
}

/// The parent of process `pid`, whoever's it is.
pub fn parent(pid: Pid) -> Option<Pid> {
    since_boot(pid).map(|process| process.parent)
}

pub fn process(pid: Pid) -> Option<Process> {
    let mut process = since_boot(pid)?;
    // A PID and time since boot can recur on the next boot. Include when
    // the boot began in the identity kept for Restore, as on Darwin.
    process.started += booted() * 1_000_000;
    Some(process)
}

/// Now, on the clock `process` tells starts by: this boot's beginning, as
/// it is kept, and the time since, as the kernel counts a start's.
pub fn now() -> u64 {
    let uptime = std::fs::read_to_string("/proc/uptime").unwrap_or_default();
    let (seconds, hundredths) = uptime.split_whitespace().next().and_then(|up| up.split_once('.')).unwrap_or_default();
    let since = seconds.parse::<u64>().unwrap_or(0) * 1_000_000 + hundredths.parse::<u64>().unwrap_or(0) * 10_000;
    booted() * 1_000_000 + since
}

/// Process `pid`, as started so many microseconds after boot.
fn since_boot(pid: Pid) -> Option<Process> {
    // comm can contain spaces, newlines, parentheses and non-UTF-8 bytes.
    let raw = std::fs::read(format!("/proc/{pid}/stat")).ok()?;
    let stat = String::from_utf8_lossy(&raw);
    let (name, fields) = stat.split_once('(')?.1.rsplit_once(") ")?;
    let mut fields = fields.split_ascii_whitespace();
    let state = fields.next()?; // field 3
    if matches!(state, "Z" | "X") {
        return None;
    }
    let parent = fields.next()?.parse().ok()?; // field 4
    let group = fields.next()?.parse::<Pid>().ok()?; // 5
    let tty = fields.nth(1)?.parse::<u64>().ok().filter(|&t| t != 0); // 7
    let foreground = fields.next()?.parse::<Pid>().ok()?.max(0); // 8
    let ticks = fields.nth(13)?.parse::<u64>().ok()?; // 22
    static HZ: std::sync::OnceLock<u64> = std::sync::OnceLock::new();
    let hz = HZ.get_or_init(|| {
        // SAFETY: _SC_CLK_TCK takes no pointers.
        let hz = unsafe { sysconf(2) };
        if hz > 0 { hz as u64 } else { 100 }
    });
    Some(Process {
        name: name.into(),
        parent,
        foreground,
        started: ticks * 1_000_000 / hz,
        tty,
        group,
        // A job's stop: a debugger's is a "t".
        stopped: state == "T",
    })
}

/// Where the Keeper keeps when this boot began, if this program has one.
static BOOT_FILE: std::sync::OnceLock<std::path::PathBuf> = std::sync::OnceLock::new();

/// Told once, as the program starts, before it asks about any process.
pub fn boot_is_kept_in(file: std::path::PathBuf) {
    let _ = BOOT_FILE.set(file);
}

/// When this boot began, in seconds since 1970. The kernel reckons it back
/// from the clock at every read, so it moves whenever the clock is set, in
/// a virtual machine time and again. Whoever names a process by its start
/// would then take it for another one, so all that share a runtime folder
/// go by what the Keeper kept there.
fn booted() -> u64 {
    static KEPT: std::sync::OnceLock<u64> = std::sync::OnceLock::new();
    static TOLD: std::sync::OnceLock<u64> = std::sync::OnceLock::new();
    KEPT.get().copied().unwrap_or_else(|| match kept_boot() {
        Some(kept) => *KEPT.get_or_init(|| kept),
        None => *TOLD.get_or_init(|| told_boot().unwrap_or(0)),
    })
}

/// When this computer started, on the clock `process` tells starts by: its
/// first process starts with it.
pub fn booted_at() -> Option<u64> {
    Some(process(1)?.started)
}

/// What the kernel tells now.
fn told_boot() -> Option<u64> {
    let stat = std::fs::read_to_string("/proc/stat").ok()?;
    stat.lines().find_map(|line| line.strip_prefix("btime ")?.parse().ok())
}

/// What the kernel named this boot, the same until the next one.
fn boot_id() -> Option<&'static str> {
    static ID: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();
    ID.get_or_init(|| Some(std::fs::read_to_string("/proc/sys/kernel/random/boot_id").ok()?.trim().to_owned())).as_deref()
}

/// What the Keeper kept, unless it was in an earlier boot.
fn kept_boot() -> Option<u64> {
    let kept = std::fs::read_to_string(BOOT_FILE.get()?).ok()?;
    kept.trim().strip_prefix(boot_id()?)?.trim_start().parse().ok()
}

/// Keeps when this boot began, unless it is kept already. Only the Keeper
/// does, under its lock and before it answers anyone. A version that kept
/// nothing may have told when this process started, as `recorded` has it:
/// the boot is then the one that keeps this true.
pub fn keep_boot(recorded: impl FnOnce() -> Option<u64>) {
    let (Some(file), Some(id)) = (BOOT_FILE.get(), boot_id()) else { return };
    if kept_boot().is_none() {
        let by_record = recorded()
            .zip(since_boot(std::process::id() as Pid))
            .and_then(|(started, this)| started.checked_sub(this.started))
            .filter(|boot| boot % 1_000_000 == 0)
            .map(|boot| boot / 1_000_000);
        let Some(boot) = by_record.or_else(told_boot) else { return };
        let partial = file.with_extension("partial");
        if std::fs::write(&partial, format!("{id} {boot}\n")).is_ok() {
            let _ = std::fs::rename(&partial, file);
        }
    }
    // This process goes by it from now on, also once the file is gone.
    booted();
}

const INPUT: u32 = 1;
const OUTPUT: u32 = 4;
const HANGUP: u32 = 8 | 16;
const ONCE: u32 = 1 << 30;
const PROCESS: u64 = 1 << 32;
const SIGNAL: u64 = 2 << 32;
const FILES: u64 = 3 << 32;
const ADD: i32 = 1;
const DEL: i32 = 2;
const MODIFY: i32 = 3;

#[derive(Debug, Default)]
struct Watches {
    // epoll has one mask per fd. The two interests can be one-shot
    // independently, including a writer waiting on a readable socket.
    io: HashMap<RawFd, (u32, u32)>,
    processes: HashMap<Pid, OwnedFd>,
    // Only used where pidfd_open is filtered or unavailable.
    fallback: HashMap<Pid, u64>,
    probe: Option<Instant>,
    timers: HashMap<usize, Instant>,
    resize: Option<File>,
    changes: Option<File>,
    // More than one open file can refer to the same inotify watch.
    vnodes: HashMap<RawFd, i32>,
}

impl Watches {
    /// Preserve the affected descriptor for one watch. Queue overflow
    /// or several watches in a batch give a general change notification.
    fn changed_file(&mut self) -> Option<usize> {
        let mut bytes = [0; 4096];
        let count = self.changes.as_mut()?.read(&mut bytes).ok()?;
        let mut found = None;
        let mut events = &bytes[..count];
        while let Some(event) = events.first_chunk::<16>() {
            // struct inotify_event { int wd; uint32_t mask, cookie, len; ... }
            let wd = i32::from_ne_bytes(*event.first_chunk()?);
            let name = u32::from_ne_bytes(*event.last_chunk()?) as usize;
            events = events.get(16 + name..)?;
            if wd < 0 {
                return Some(0);
            }
            // Ignore late notifications from a removed watch.
            for (&fd, &watch) in &self.vnodes {
                if wd == watch && found.replace(fd as usize).is_some_and(|old| old != fd as usize) {
                    return Some(0);
                }
            }
        }
        found
    }
}

#[derive(Debug)]
pub struct Kqueue {
    ep: OwnedFd,
    watches: RefCell<Watches>,
}

fn owned(fd: i32) -> io::Result<OwnedFd> {
    // SAFETY: called only on newly created descriptors.
    Ok(unsafe { OwnedFd::from_raw_fd(check(fd)?) })
}

impl Kqueue {
    pub fn new() -> io::Result<Self> {
        // SAFETY: epoll_create1 returns a fresh descriptor or -1.
        let ep = owned(unsafe { epoll_create1(CLOEXEC) })?;
        Ok(Self {
            ep,
            watches: RefCell::default(),
        })
    }

    fn set(&self, op: i32, fd: RawFd, events: u32, token: u64) -> io::Result<()> {
        let mut event = Ready { events, token };
        // SAFETY: the kernel copies this event synchronously.
        check(unsafe { epoll_ctl(self.ep.as_raw_fd(), op, fd, &mut event) }).map(drop)
    }

    pub fn change(&self, ident: usize, filter: i16, flags: u16, _: u32) -> io::Result<()> {
        let mut watches = self.watches.borrow_mut();
        let fd = ident as i32;
        match filter {
            EVFILT_PROC => {
                if watches.processes.contains_key(&fd) || watches.fallback.contains_key(&fd) {
                    return Ok(());
                }
                // SAFETY: __NR_pidfd_open(pid, 0) returns an owned fd.
                let process = match owned(unsafe { syscall(434, fd, 0u32) as i32 }) {
                    Err(e) if matches!(e.raw_os_error(), Some(1 | 13 | 38)) => {
                        let started = process(fd)
                            .map(|p| p.started)
                            .ok_or_else(|| io::Error::from_raw_os_error(ESRCH))?;
                        watches.fallback.insert(fd, started);
                        watches.probe.get_or_insert_with(Instant::now);
                        return Ok(());
                    }
                    result => result?,
                };
                self.set(ADD, process.as_raw_fd(), INPUT, PROCESS | ident as u64)?;
                watches.processes.insert(fd, process);
            }
            EVFILT_SIGNAL if fd == SIGWINCH => {
                let mut mask = [0u32; 32];
                mask[0] = 1 << (SIGWINCH - 1);
                // SAFETY: attach runs on one thread. The mask is a full
                // sigset_t and only SIGWINCH is blocked, until attach exits.
                let signal = unsafe {
                    check(sigprocmask(0, mask.as_ptr(), ptr::null_mut()))?;
                    owned(signalfd(-1, mask.as_ptr(), CLOEXEC | O_NONBLOCK))?
                };
                self.set(ADD, signal.as_raw_fd(), INPUT, SIGNAL | ident as u64)?;
                watches.resize = Some(signal.into());
            }
            EVFILT_VNODE if flags & EV_DELETE != 0 => {
                if let Some(wd) = watches.vnodes.remove(&fd) {
                    if watches.vnodes.is_empty() {
                        watches.changes = None;
                    } else if !watches.vnodes.values().any(|&other| other == wd) {
                        let changes = watches.changes.as_ref().unwrap().as_raw_fd();
                        // SAFETY: both numbers came from this inotify
                        // instance. An unlinked inode can already be gone.
                        unsafe { inotify_rm_watch(changes, wd) };
                    }
                }
            }
            EVFILT_VNODE => {
                if watches.changes.is_none() {
                    // SAFETY: inotify_init1 returns a fresh descriptor.
                    let file = owned(unsafe { inotify_init1(CLOEXEC | O_NONBLOCK) })?;
                    self.set(ADD, file.as_raw_fd(), INPUT, FILES)?;
                    watches.changes = Some(file.into());
                }
                let path = CString::new(format!("/proc/self/fd/{fd}")).unwrap();
                let changes = watches.changes.as_ref().unwrap().as_raw_fd();
                // SAFETY: watch the opened inode, including replacement
                // through its parent. Never wake for a plain read or open.
                let wd = match check(unsafe { inotify_add_watch(changes, path.as_ptr(), 0x0fce) }) {
                    Ok(wd) => wd,
                    Err(error) => {
                        if watches.vnodes.is_empty() {
                            watches.changes = None;
                        }
                        return Err(error);
                    }
                };
                watches.vnodes.insert(fd, wd);
            }
            EVFILT_READ | EVFILT_WRITE => {
                let bit = if filter == EVFILT_READ { INPUT } else { OUTPUT };
                let add = flags & EV_DELETE == 0;
                let once = if flags & EV_ONESHOT != 0 { bit } else { 0 };
                let old = watches.io.get(&fd).copied();
                let (active, single) = old.unwrap_or_default();
                let active = if add { active | bit } else { active & !bit };
                let single = (single & !bit) | once;
                if active == 0 {
                    if watches.io.remove(&fd).is_some() {
                        self.set(DEL, fd, 0, 0)?;
                    }
                    return Ok(());
                }
                let mask = active | if single == active { ONCE } else { 0 };
                let op = if old.is_some() { MODIFY } else { ADD };
                match self.set(op, fd, mask, ident as u64) {
                    Ok(()) => {
                        watches.io.insert(fd, (active, single));
                    }
                    // Closing an fd silently removes its kernel watch. A new
                    // socket with that number must start with fresh interests.
                    Err(e) if op == MODIFY && e.kind() == io::ErrorKind::NotFound => {
                        watches.io.remove(&fd);
                        if add {
                            self.set(ADD, fd, bit | if once != 0 { ONCE } else { 0 }, ident as u64)?;
                            watches.io.insert(fd, (bit, once));
                        }
                    }
                    Err(e) => return Err(e),
                }
            }
            _ => return Err(io::ErrorKind::InvalidInput.into()),
        }
        Ok(())
    }

    pub fn after(&self, ident: usize, delay: Duration) -> io::Result<()> {
        self.watches.borrow_mut().timers.insert(ident, Instant::now() + delay);
        Ok(())
    }

    pub fn wait(&self, events: &mut [Kevent], timeout: Option<Duration>) -> io::Result<usize> {
        let mut watches = self.watches.borrow_mut();
        let deadline = watches.timers.values().copied().chain(watches.probe).min();
        let left = deadline.map(|when| when.saturating_duration_since(Instant::now()));
        let ms = timeout.into_iter().chain(left).min().map_or(-1, |delay| {
            delay.as_nanos().div_ceil(1_000_000).min(i32::MAX as u128) as i32
        });
        let mut ready = [Ready::default(); 64];
        // Each descriptor can yield two independent events.
        let max = ready.len().min(events.len() / 2);
        // SAFETY: max bounds the kernel's writes to ready.
        let n = unsafe { epoll_wait(self.ep.as_raw_fd(), ready.as_mut_ptr(), max as i32, ms) };
        if n < 0 {
            let err = io::Error::last_os_error();
            return if err.kind() == io::ErrorKind::Interrupted {
                Ok(0)
            } else {
                Err(err)
            };
        }
        let mut count = 0;
        let mut emit = |ident, filter| {
            events[count] = Kevent {
                ident,
                filter,
                flags: 0,
                fflags: 0,
                data: 0,
                udata: 0,
            };
            count += 1;
        };
        for &Ready { token, events: bits } in &ready[..n as usize] {
            let fd = token as i32;
            let id = fd as usize;
            match token & !0xffff_ffff {
                PROCESS => {
                    if watches.processes.remove(&fd).is_some() {
                        emit(id, EVFILT_PROC);
                    }
                }
                SIGNAL => {
                    let _ = watches.resize.as_mut().unwrap().read(&mut [0; 128]);
                    emit(id, EVFILT_SIGNAL);
                }
                FILES => {
                    if let Some(file) = watches.changed_file() {
                        emit(file, EVFILT_VNODE);
                    }
                }
                _ => {
                    let Some((active, single)) = watches.io.get_mut(&fd) else {
                        continue;
                    };
                    let fired = if bits & HANGUP != 0 { *active } else { bits & *active };
                    if fired & INPUT != 0 {
                        emit(id, EVFILT_READ);
                    }
                    if fired & OUTPUT != 0 {
                        emit(id, EVFILT_WRITE);
                    }
                    if fired & *single != 0 {
                        let all_once = *single == *active;
                        *active &= !(fired & *single);
                        *single &= !fired;
                        // Keep a disabled EPOLLONESHOT for rearming by MOD.
                        if !all_once || *active != 0 {
                            let mask = *active | if *active == *single { ONCE } else { 0 };
                            self.set(MODIFY, fd, mask, token)?;
                        }
                    }
                }
            }
        }
        let now = Instant::now();
        if watches.probe.is_some_and(|when| when <= now) {
            watches.fallback.retain(|&pid, started| {
                if count == events.len() || process(pid).is_some_and(|p| p.started == *started) {
                    return true;
                }
                events[count] = Kevent {
                    ident: pid as usize,
                    filter: EVFILT_PROC,
                    flags: 0,
                    fflags: 0,
                    data: 0,
                    udata: 0,
                };
                count += 1;
                false
            });
            watches.probe = (!watches.fallback.is_empty()).then_some(now + Duration::from_millis(100));
        }
        watches.timers.retain(|&ident, when| {
            if *when > now || count == events.len() {
                return true;
            }
            events[count] = Kevent {
                ident,
                filter: EVFILT_TIMER,
                flags: 0,
                fflags: 0,
                data: 0,
                udata: 0,
            };
            count += 1;
            false
        });
        Ok(count)
    }
}

/// Has two paths change places in one step, whatever they are: each is there
/// all the time, as the one or as the other, also where this process ends in
/// the middle. Both on one disk, which has to know how: most do, and those of
/// other computers do not.
pub fn exchange_paths(a: &std::path::Path, b: &std::path::Path) -> io::Result<()> {
    use std::os::unix::ffi::OsStrExt;
    let a = CString::new(a.as_os_str().as_bytes())?;
    let b = CString::new(b.as_os_str().as_bytes())?;
    // SAFETY: both NUL-terminated paths outlive this system call.
    check(unsafe { renameat2(-100, a.as_ptr(), -100, b.as_ptr(), 2) }).map(drop)
}

/// Asked of the kernel itself: not every C library has a name for it.
///
/// # Safety
/// Both names are terminated, and the directories are open or -100.
pub unsafe fn renameat2(old_dir: i32, old: *const c_char, new_dir: i32, new: *const c_char, flags: u32) -> i32 {
    const NUMBER: i64 = if cfg!(target_arch = "aarch64") { 276 } else { 316 };
    // SAFETY: the caller's; the kernel takes these five.
    unsafe { syscall(NUMBER, old_dir, old, new_dir, new, flags) as i32 }
}

#[cfg(test)]
#[test]
fn gtk_shows_the_picture_by_opengl_and_the_person_s_programs_get_back_what_they_had() {
    let set = |debug: &str, renderer: &str, minor| {
        let value = |text: &str| (!text.is_empty()).then(|| text.into());
        let set = desktop(&value(debug), &value(renderer), minor);
        set.into_iter().map(|(name, value)| format!("{name}={}", value.to_string_lossy())).collect::<Vec<_>>()
    };
    assert_eq!(set("", "", Some(24)), ["GDK_DEBUG=gl-prefer-gl", "GSK_RENDERER=gl"]);
    assert_eq!(set("", "", Some(18)), ["GDK_DEBUG=gl-prefer-gl", "GSK_RENDERER=ngl"]);
    // What the person chose stands, and without GTK there is nothing to choose.
    assert_eq!(set("frames", "vulkan", Some(24)), ["GDK_DEBUG=frames,gl-prefer-gl"]);
    assert_eq!(set("gl-prefer-gl", "", None), [""; 0]);

    let mut env = ["GDK_DEBUG=gl-prefer-gl", "GSK_RENDERER=gl", "GSK_RENDERERS=mine", "A=b"].map(String::from).into();
    as_it_was(&mut env, &[("GDK_DEBUG", None), ("GSK_RENDERER", Some("cairo".into()))]);
    assert_eq!(env, ["GSK_RENDERERS=mine", "A=b", "GSK_RENDERER=cairo"]);
}

#[cfg(test)]
#[test]
fn restricted_kernel_watch_recognizes_an_exit_once_and_returns_to_idle() {
    let mut child = std::process::Command::new("/bin/sh")
        .args(["-c", "read a"])
        .stdin(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let pid = child.id() as Pid;
    let kq = Kqueue::new().unwrap();
    let started = process(pid).unwrap().started;
    kq.watches.borrow_mut().fallback.insert(pid, started);
    kq.watches.borrow_mut().probe = Some(Instant::now());
    let mut events = [Kevent {
        ident: 0,
        filter: 0,
        flags: 0,
        fflags: 0,
        data: 0,
        udata: 0,
    }; 2];
    assert_eq!(kq.wait(&mut events, Some(Duration::ZERO)).unwrap(), 0);
    drop(child.stdin.take());
    child.wait().unwrap();
    assert_eq!(kq.wait(&mut events, Some(Duration::from_secs(1))).unwrap(), 1);
    assert_eq!((events[0].filter, events[0].ident), (EVFILT_PROC, pid as usize));
    assert!(kq.watches.borrow().probe.is_none());
}

impl Termios {
    pub(super) fn edits_line(&self) -> bool {
        const ICANON: u32 = 0x2;
        const ECHO: u32 = 0x8;
        const ISIG: u32 = 0x1;
        self.flags[3] & (ICANON | ECHO | ISIG) == ISIG // c_lflag
    }

    /// Whether it gives whole lines, and whether it shows what is typed.
    pub(super) fn lines_and_echo(&self) -> (bool, bool) {
        (self.flags[3] & 0x2 != 0, self.flags[3] & 0x8 != 0) // ICANON, ECHO
    }

    pub(super) fn keep_editor_flags(&mut self, saved: &Self) {
        self.flags[1] = saved.flags[1]; // c_oflag
    }
}

#[repr(C)]
struct Passwd {
    name: *mut c_char,
    password: *mut c_char,
    uid: u32,
    gid: u32,
    gecos: *mut c_char,
    dir: *mut c_char,
    shell: *mut c_char,
}

unsafe extern "C" {
    fn getpwuid_r(uid: u32, entry: *mut Passwd, buffer: *mut c_char, size: usize, found: *mut *mut Passwd) -> c_int;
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

/// A folder is cloned whole on APFS alone: `cp --reflink` does it here.
pub fn clone_tree(_: &std::path::Path, _: &std::path::Path) -> io::Result<()> {
    Err(io::ErrorKind::Unsupported.into())
}

/// Whether the disk shares blocks between copies is asked of `cp` here.
pub fn copies_cheaply(_: &std::path::Path) -> bool {
    false
}

#[cfg(test)]
#[test]
fn a_computer_is_short_of_memory_where_little_is_left_or_programs_wait_for_it() {
    let info = |left: u64| format!("MemTotal:       32000000 kB\nMemFree:          100000 kB\nMemAvailable:   {left} kB\n");
    let waits = |share: &str| format!("some avg10=0.00 avg60={share} avg300=0.00 total=5\nfull avg10=0.00 avg60=0.00 avg300=0.00 total=1\n");
    assert!(scarce(&info(3_000_000), "") && !scarce(&info(3_300_000), ""));
    assert!(scarce(&info(16_000_000), &waits("12.50")) && !scarce(&info(16_000_000), &waits("9.99")));
    assert!(!scarce("", ""));
}
