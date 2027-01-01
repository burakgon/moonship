//! Handing a running process over to the binary now installed at its path,
//! in place: the same pid, the same children, the same open files
//! (ADR-0005). The Keeper and the Core both hand off this way. Each writes
//! what it knows as one frame to an unlinked file; the next version checks
//! it first, and only then does the running one commit to exec.
//!
//! What crosses a Handoff includes frames still in flight on the Keeper's
//! link and on clients' sockets, and for a moment a new Keeper talks to an
//! old Core. So the encodings in `wire` and `link` fall under the same rule
//! as the states: a version reads every format the version before it
//! wrote, or refuses the Handoff before anything is lost.

use crate::runtime::Runtime;
use crate::sys;
use crate::wire::{Reader, Writer};
use std::collections::BTreeMap;
use std::ffi::CString;
use std::fs::File;
use std::io::{self, Read, Seek, Write};
use std::os::fd::{AsRawFd, RawFd};
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// Bumped whenever the Core's encoding changes. A version reads every format
/// it was released to accept, and refuses the rest before anything is lost.
pub const VERSION: u32 = 10;
const TAG: u8 = b'H';

/// Hands this process over to `exe`, running as `role` (`core` or
/// `keeper`), with `state` and the descriptors in `inherited`. Where `trial`
/// names a variable, the next version first begins with all of that in a
/// process of its own, which it is told by it. Returns only if the Handoff
/// did not happen, with the reason; the running version then simply carries
/// on, exactly as it was.
pub fn hand_over(runtime: &Runtime, exe: &Path, role: &str, var: &str, trial: Option<&str>, state: &[u8], inherited: &[RawFd]) -> String {
    let mut file = match state_file(runtime, state) {
        Ok(file) => file,
        Err(e) => return format!("could not write the handoff state: {e}"),
    };
    let asked = which(exe);
    if let Err(reason) = check_next_version(exe, role, &file) {
        return reason;
    }
    let fds: Vec<RawFd> = inherited.iter().copied().chain([file.as_raw_fd()]).collect();
    for &fd in &fds {
        let _ = sys::set_cloexec(fd, false);
    }
    let shown = trial.map_or(Ok(()), |trial| try_next_version(exe, role, var, trial, &mut file));
    let reason = match shown.and_then(|()| rewind(&mut file)) {
        Err(reason) => reason,
        // Of another file nothing is known.
        Ok(()) if which(exe).is_some_and(|now| Some(now) != asked) => "the new version was replaced while it was asked".into(),
        Ok(()) => format!("could not start the new version: {}", exec_as(exe, role, var, file.as_raw_fd())),
    };
    for &fd in &fds {
        let _ = sys::set_cloexec(fd, true);
    }
    reason
}

/// Which file stands somewhere: another one, or one written anew, is another.
pub type Which = (u64, u64, u64, i64, i64);

pub fn which(exe: &Path) -> Option<Which> {
    let file = std::fs::metadata(exe).ok()?;
    Some((file.dev(), file.ino(), file.len(), file.mtime(), file.mtime_nsec()))
}

/// What read the file before did so through a duplicate, which shares its
/// offset.
fn rewind(file: &mut File) -> Result<(), String> {
    file.rewind().map_err(|e| format!("could not rewind the handoff state: {e}"))
}

/// Asks `exe` whether it could take `state` over as `role`, committing to
/// nothing.
pub fn check(runtime: &Runtime, exe: &Path, role: &str, state: &[u8]) -> Result<(), String> {
    let file = state_file(runtime, state).map_err(|e| format!("could not write the handoff state: {e}"))?;
    check_next_version(exe, role, &file)
}

/// `moonship <role> --check-handoff`: run by the version being handed to,
/// before the running version commits. Reads the state from standard input
/// and succeeds only if this version can take it over.
pub fn check_stdin(decode: impl Fn(&[u8]) -> Result<(), String>) -> Result<(), String> {
    let mut bytes = Vec::new();
    std::io::stdin().read_to_end(&mut bytes).map_err(|e| e.to_string())?;
    decode(&bytes)
}

/// Reads the state the previous version handed down through `fd`.
pub fn read_state(fd: RawFd) -> io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    File::from(sys::adopt(fd)?).read_to_end(&mut bytes)?;
    Ok(bytes)
}

pub fn parse_fd(value: &str) -> io::Result<RawFd> {
    value.parse().map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, format!("not a descriptor: {value}")))
}

/// Writes the state to a file nobody else can open: it is unlinked as soon
/// as it exists, and lives on only through its descriptor.
fn state_file(runtime: &Runtime, state: &[u8]) -> io::Result<File> {
    let path = runtime.dir.join(format!("handoff-{}", std::process::id()));
    let _ = std::fs::remove_file(&path);
    // What it carries is for nobody else to read, even for the moment it
    // has a name.
    let mut file = File::options().read(true).write(true).create_new(true).mode(0o600).open(&path)?;
    std::fs::remove_file(&path)?;
    file.write_all(state)?;
    file.rewind()?;
    Ok(file)
}

/// Once exec succeeds there is nothing to fall back to, so what is asked here
/// and in `try_next_version` is the last that can refuse a Handoff safely.
fn check_next_version(exe: &Path, role: &str, state: &File) -> Result<(), String> {
    let stdin = state.try_clone().map_err(|e| e.to_string())?;
    let mut command = Command::new(exe);
    command.args([role, "--check-handoff"]).stdin(stdin).stdout(Stdio::null());
    agrees(&mut command, "could not run the new version", "the new version refused the handoff").map(drop)
}

/// The version that `exe` says it is.
pub fn version_of(exe: &Path) -> Option<String> {
    let mut command = Command::new(exe);
    command.arg("--version").stdin(Stdio::null()).stdout(Stdio::piped());
    let said = agrees(&mut command, "could not ask it", "it does not say its version").ok()?;
    crate::versions::scan(&String::from_utf8_lossy(&said)).map(str::to_owned)
}

/// Begins `exe` as `role` as it is to be executed, but for the variable
/// `trial` in place of `var`: in a process of its own, which has the
/// descriptors as this one's next version is to have them, adopts them and
/// ends. So whatever keeps it from beginning does so here, where this version
/// is still there. One of before this was asked finds the Keeper's lock held,
/// and ends as if it agreed.
fn try_next_version(exe: &Path, role: &str, var: &str, trial: &str, state: &mut File) -> Result<(), String> {
    rewind(state)?;
    let mut command = Command::new(exe);
    command.arg(role).env(trial, state.as_raw_fd().to_string()).env_remove(var).stdin(Stdio::null()).stdout(Stdio::null());
    agrees(&mut command, "could not start the new version", "the new version cannot begin").map(drop)
}

/// What a program that has ended said. Another one that it began can hold the
/// other end for as long as it likes: that is not waited for.
fn said(pipe: Option<impl Read + AsRawFd>) -> Vec<u8> {
    let mut said = Vec::new();
    if let Some(mut pipe) = pipe {
        let _ = sys::set_nonblocking(pipe.as_raw_fd());
        let _ = pipe.read_to_end(&mut said);
    }
    said
}

/// What `command` says, where it ends well within five seconds: else why it
/// does not, `unrun` where it could not be run, `refused` with its own words
/// where it says no.
fn agrees(command: &mut Command, unrun: &str, refused: &str) -> Result<Vec<u8>, String> {
    let mut child = command.stderr(Stdio::piped()).spawn().map_err(|e| format!("{unrun}: {e}"))?;
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => return Ok(said(child.stdout.take())),
            Ok(Some(_)) => return Err(format!("{refused}: {}", String::from_utf8_lossy(&said(child.stderr.take())).trim())),
            Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(1)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return Err("the new version did not answer in time".into());
            }
        }
    }
}

/// Executes `exe role` in this process, with the environment it has now
/// plus where to find the state.
fn exec_as(exe: &Path, role: &str, var: &str, state: RawFd) -> io::Error {
    let nul = |_| io::Error::new(io::ErrorKind::InvalidInput, "a NUL byte in the command");
    let path = match CString::new(exe.as_os_str().as_bytes()).map_err(nul) {
        Ok(path) => path,
        Err(e) => return e,
    };
    let role = match CString::new(role).map_err(nul) {
        Ok(role) => role,
        Err(e) => return e,
    };
    sys::exec(&path.clone(), &[path, role], &environment_with(var, state.unsigned_abs()))
}

/// This process's environment, with `number` for `var`. What a Core was told of
/// others that fell is not for the next version.
pub fn environment_with(var: &str, number: u32) -> Vec<CString> {
    let mut envp: Vec<CString> = std::env::vars_os()
        .filter(|(key, _)| key != var && key != crate::link::FALLS)
        .filter_map(|(key, value)| {
            let mut entry = key.into_vec();
            entry.push(b'=');
            entry.extend_from_slice(value.as_bytes());
            CString::new(entry).ok()
        })
        .collect();
    envp.push(CString::new(format!("{var}={number}")).expect("no NUL in a variable name and a number"));
    envp
}

/// The message inside `bytes` if they are exactly one frame, whatever its
/// size: a state read from a file is not a peer's frame, and MAX_FRAME does
/// not concern it.
pub fn whole_frame(bytes: &[u8]) -> Option<&[u8]> {
    let (len, message) = bytes.split_first_chunk::<4>()?;
    (u32::from_le_bytes(*len) as usize == message.len()).then_some(message)
}

#[derive(Debug, Default)]
pub struct State {
    pub next_id: u32,
    pub listener: RawFd,
    /// The socket pair to the Keeper, with what was half read or unsent: 0
    /// where a Keeper asks that has no Core.
    pub keeper: RawFd,
    pub keeper_inbox: Vec<u8>,
    pub keeper_outbox: Vec<u8>,
    /// The client that asked for the Handoff, unless it has gone: the new
    /// version answers it.
    pub requester: Option<RawFd>,
    pub terminals: Vec<TerminalState>,
    pub clients: Vec<ClientState>,
    /// Where every Terminal sits, as `layout::Layout::encode` writes it.
    /// Since version 4.
    pub layout: Vec<u8>,
    /// The clients following the Sidebar: the new version tells them
    /// everything again. Since version 5.
    pub followers: Vec<RawFd>,
    /// The most recently used window last. Since version 7.
    pub windows: Vec<Window>,
    /// The far ends of Bridges the Core began, which are its children still.
    /// Since version 9, written only where there is one: with none, a version
    /// that knows of none takes over as before.
    pub far_ends: Vec<FarEnd>,
    /// The updates of this computer, as their file is to have them
    /// (`updates::Book`). Since version 10, written only where that file does
    /// not: the disk did not take it yet.
    pub updates: Vec<u8>,
}

/// The far end of a Bridge that the Core began (ADR-0067), and the process
/// that asked for it: each with when it started, as a number alone may be
/// another's by now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FarEnd {
    pub pid: i32,
    pub started: u64,
    pub asker: i32,
    pub asker_started: u64,
}

#[derive(Clone, Debug)]
pub struct Window {
    /// The request connection, separate from each Pane's screen stream.
    pub client: RawFd,
    pub panes: BTreeMap<u32, Presentation>,
}

/// A window can follow a remotely selected pane while retaining priority
/// on another. Keep this per pane through a Core upgrade.
#[derive(Clone, Copy, Debug)]
pub struct Presentation {
    pub size: crate::wire::WindowSize,
    pub passive: bool,
}

#[derive(Debug)]
pub struct TerminalState {
    pub id: u32,
    pub pid: i32,
    pub cols: u16,
    pub rows: u16,
    pub exit_status: Option<i32>,
    pub paused: bool,
    pub ended: bool,
    pub watchers: Vec<RawFd>,
    /// Clients waiting for the program to exit.
    pub waiters: Vec<RawFd>,
    /// Attach clients, and those of them sent nothing until they catch up.
    pub viewers: Vec<RawFd>,
    pub stale: Vec<RawFd>,
    /// Bytes of output received so far, and how many the Keeper's
    /// checkpoint covers.
    pub received: u64,
    pub checkpointed: u64,
    /// The screen as terminal output; see `vt::Screen::snapshot`.
    pub screen: Vec<u8>,
    /// The number of the history's first row, which terminal output cannot
    /// carry; see `vt::Screen::history_start`.
    pub history_start: u64,
    /// The size of a cell in pixels, if a window told it. Since version 6.
    pub cell: Option<(u16, u16)>,
}

#[derive(Debug)]
pub struct ClientState {
    pub fd: RawFd,
    pub inbox: Vec<u8>,
    pub outbox: Vec<u8>,
    /// Bytes of screens in its outbox, at most.
    pub screens: u64,
}

impl State {
    pub fn encode(&self) -> Vec<u8> {
        let mut w = Writer::default();
        let version = if !self.updates.is_empty() { VERSION } else if !self.far_ends.is_empty() { 9 } else { 8 };
        w.tag(TAG).u32(version).u32(self.next_id).u32(self.listener as u32);
        w.u32(self.keeper as u32).bytes(&self.keeper_inbox).bytes(&self.keeper_outbox);
        w.u32(self.requester.map_or(u32::MAX, |fd| fd as u32)).u32(self.terminals.len() as u32);
        for t in &self.terminals {
            w.u32(t.id).u32(t.pid as u32).u32(u32::from(t.cols) << 16 | u32::from(t.rows));
            w.u32(t.exit_status.is_some() as u32 | (t.paused as u32) << 1 | (t.ended as u32) << 2);
            w.u32(t.exit_status.unwrap_or(0) as u32);
            w.u32(t.watchers.len() as u32);
            for &fd in &t.watchers {
                w.u32(fd as u32);
            }
            for fds in [&t.waiters, &t.viewers, &t.stale] {
                w.u32(fds.len() as u32);
                for &fd in fds {
                    w.u32(fd as u32);
                }
            }
            w.u64(t.received).u64(t.checkpointed).bytes(&t.screen).u64(t.history_start);
            w.u32(t.cell.map_or(0, |(width, height)| u32::from(width) << 16 | u32::from(height)));
        }
        w.u32(self.clients.len() as u32);
        for c in &self.clients {
            w.u32(c.fd as u32).bytes(&c.inbox).bytes(&c.outbox).u64(c.screens);
        }
        w.bytes(&self.layout);
        w.u32(self.followers.len() as u32);
        for &fd in &self.followers {
            w.u32(fd as u32);
        }
        w.u32(self.windows.len() as u32);
        for window in &self.windows {
            w.u32(window.client as u32).u32(window.panes.len() as u32);
            for (&id, pane) in &window.panes {
                pane.size.write(w.u32(id));
                w.u32(pane.passive.into());
            }
        }
        if version >= 9 {
            w.u32(self.far_ends.len() as u32);
            for far in &self.far_ends {
                w.u32(far.pid as u32).u64(far.started).u32(far.asker as u32).u64(far.asker_started);
            }
        }
        if version >= 10 {
            w.bytes(&self.updates);
        }
        w.finish()
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, String> {
        let message = whole_frame(bytes).ok_or("the handoff state is not one whole frame")?;
        let mut r = Reader(message);
        if r.u8() != Some(TAG) {
            return Err("this is not a handoff state".into());
        }
        let version = match r.u32() {
            Some(v @ 1..=VERSION) => v,
            Some(v) => return Err(format!("handoff state version {v} is not supported (this version reads 1 to {VERSION})")),
            None => return Err("the handoff state is truncated".into()),
        };
        Self::fields(&mut r, version).and_then(|state| r.end(state)).ok_or_else(|| "the handoff state is malformed".into())
    }

    fn fields(r: &mut Reader, version: u32) -> Option<Self> {
        let (next_id, listener) = (r.u32()?, r.u32()? as RawFd);
        let (keeper, keeper_inbox, keeper_outbox) = (r.u32()? as RawFd, r.bytes()?.to_vec(), r.bytes()?.to_vec());
        let requester = match r.u32()? {
            u32::MAX => None,
            fd => Some(fd as RawFd),
        };
        let mut terminals = Vec::new();
        for _ in 0..r.u32()? {
            let (id, pid, size) = (r.u32()?, r.u32()? as i32, r.u32()?);
            let (flags, status) = (r.u32()?, r.u32()? as i32);
            let mut watchers = Vec::new();
            for _ in 0..r.u32()? {
                watchers.push(r.u32()? as RawFd);
            }
            let mut fds = || -> Option<Vec<RawFd>> { (0..r.u32()?).map(|_| r.u32().map(|fd| fd as RawFd)).collect() };
            let waiters = fds()?;
            // Version 1 kept viewers among the watchers.
            let (viewers, stale) = if version >= 2 { (fds()?, fds()?) } else { (Vec::new(), Vec::new()) };
            let (received, checkpointed, screen) = (r.u64()?, r.u64()?, r.bytes()?.to_vec());
            let history_start = if version >= 3 { r.u64()? } else { 0 };
            let cell = if version >= 6 { Some(r.u32()?) } else { None };
            let cell = cell.map(|cell| ((cell >> 16) as u16, cell as u16)).filter(|&(w, h)| w > 0 && h > 0);
            terminals.push(TerminalState {
                id,
                pid,
                cols: (size >> 16) as u16,
                rows: size as u16,
                exit_status: (flags & 1 != 0).then_some(status),
                paused: flags & 2 != 0,
                ended: flags & 4 != 0,
                watchers,
                waiters,
                viewers,
                stale,
                received,
                checkpointed,
                screen,
                history_start,
                cell,
            });
        }
        let mut clients = Vec::new();
        for _ in 0..r.u32()? {
            let (fd, inbox, outbox) = (r.u32()? as RawFd, r.bytes()?.to_vec(), r.bytes()?.to_vec());
            let screens = if version >= 2 { r.u64()? } else { 0 };
            clients.push(ClientState { fd, inbox, outbox, screens });
        }
        let layout = if version >= 4 { r.bytes()?.to_vec() } else { Vec::new() };
        let mut followers = Vec::new();
        if version >= 5 {
            for _ in 0..r.u32()? {
                followers.push(r.u32()? as RawFd);
            }
        }
        let mut windows = Vec::new();
        if version >= 7 {
            for _ in 0..r.u32()? {
                let client = r.u32()? as RawFd;
                let mut panes = BTreeMap::new();
                for _ in 0..r.u32()? {
                    let id = r.u32()?;
                    let size = crate::wire::WindowSize::read(r)?;
                    let passive = if version >= 8 {
                        match r.u32()? {
                            0 => false,
                            1 => true,
                            _ => return None,
                        }
                    } else {
                        false
                    };
                    panes.insert(id, Presentation { size, passive });
                }
                windows.push(Window { client, panes });
            }
        }
        let mut far_ends = Vec::new();
        if version >= 9 {
            for _ in 0..r.u32()? {
                far_ends.push(FarEnd { pid: r.u32()? as i32, started: r.u64()?, asker: r.u32()? as i32, asker_started: r.u64()? });
            }
        }
        let updates = if version >= 10 { r.bytes()?.to_vec() } else { Vec::new() };
        Some(State {
            updates,
            far_ends,
            windows,
            next_id,
            listener,
            keeper,
            keeper_inbox,
            keeper_outbox,
            requester,
            terminals,
            clients,
            layout,
            followers,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_restore_old_offers_and_reject_an_invalid_follow_flag() {
        fn frame(version: u32, flag: Option<u32>) -> Vec<u8> {
            let mut w = Writer::default();
            w.tag(TAG).u32(version).u32(2).u32(3).u32(4).bytes(&[]).bytes(&[]).u32(u32::MAX);
            w.u32(0).u32(0).bytes(&[]).u32(0); // Terminals, clients, layout, followers.
            w.u32(1).u32(5).u32(1).u32(1); // One window showing one pane.
            w.u32(80 << 16 | 24).u32(9 << 16 | 18).u32(0xffffff).u32(0).u32(0xffffff);
            if let Some(value) = flag {
                w.u32(value);
            }
            w.finish()
        }
        let old = State::decode(&frame(7, None)).unwrap();
        assert!(!old.windows[0].panes[&1].passive);
        assert_eq!(old.encode(), frame(8, Some(0)));
        let current = State::decode(&frame(8, Some(1))).unwrap();
        assert!(current.windows[0].panes[&1].passive);
        assert_eq!(current.encode(), frame(8, Some(1)));
        assert!(State::decode(&frame(8, None)).is_err());
        assert!(State::decode(&frame(8, Some(2))).is_err());
        // The far ends the Core began go along; with none it is told as
        // before, for a version that knows of none.
        let mut state = current;
        state.far_ends = vec![FarEnd { pid: 90, started: 5 << 40, asker: 520, asker_started: 4 << 40 }, FarEnd { pid: 91, started: 7, asker: 521, asker_started: 6 }];
        let told = state.encode();
        assert_eq!(told[5..9], 9u32.to_le_bytes());
        assert_eq!(State::decode(&told).unwrap().far_ends, state.far_ends);
        assert!(State::decode(&[&(told.len() as u32 - 5).to_le_bytes()[..], &told[4..told.len() - 1]].concat()).is_err());
        // So do the updates whose file could not be written, with far ends or
        // without.
        for far_ends in [state.far_ends.clone(), Vec::new()] {
            (state.far_ends, state.updates) = (far_ends, b"{\"last\":4}".to_vec());
            let told = state.encode();
            assert_eq!(told[5..9], 10u32.to_le_bytes());
            let again = State::decode(&told).unwrap();
            assert_eq!((&again.far_ends, &again.updates), (&state.far_ends, &state.updates));
        }
    }
}
