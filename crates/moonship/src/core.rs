//! The Core: runs every Terminal, keeps its screen, and serves the `moonship`
//! command over a Unix socket. One thread, one kernel event queue.

use crate::handoff::{ClientState, State, TerminalState};
use crate::runtime::Runtime;
use crate::sys::{self, Kevent, Kqueue, Pid};
use crate::wire::{self, Reply, Request};
use std::collections::{BTreeMap, HashMap};
use std::ffi::CString;
use std::fs::File;
use std::io::{self, Read, Seek, Write};
use std::os::fd::{AsRawFd, OwnedFd, RawFd};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const COLS: u16 = 80;
const ROWS: u16 = 24;

/// A watcher owed more than this stops the Core reading its Terminal, so the
/// program waits instead of anything being dropped. Reading resumes once
/// every watcher is owed less than `RESUME_BELOW`.
const PAUSE_ABOVE: usize = 1 << 20;
const RESUME_BELOW: usize = 256 << 10;

/// The variable through which a Core finds the state its previous version
/// handed down.
const HANDOFF_VAR: &str = "MOONSHIP_HANDOFF";

pub fn run() -> io::Result<()> {
    let runtime = Runtime::locate();
    let core = match std::env::var(HANDOFF_VAR) {
        Ok(fd) => {
            let fd = fd.parse().map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "bad handoff fd"))?;
            Core::restore(runtime, fd)?
        }
        Err(_) => match Core::start(runtime)? {
            Some(core) => core,
            None => return Ok(()), // another Core already serves this runtime directory
        },
    };
    core.serve()
}

struct Terminal {
    pid: Pid,
    master: File,
    cols: u16,
    rows: u16,
    screen: vt::Screen,
    /// Input the program has not taken yet.
    input: Vec<u8>,
    exit_status: Option<i32>,
    watchers: Vec<RawFd>,
    /// Reading stopped until its watchers catch up.
    paused: bool,
    /// Its program and every process it started have closed the terminal.
    ended: bool,
}

struct Client {
    stream: UnixStream,
    inbox: Vec<u8>,
    outbox: Vec<u8>,
}

/// What a watched file descriptor belongs to.
#[derive(Clone, Copy)]
enum Source {
    Listener,
    Client,
    Terminal(u32),
}

struct Core {
    runtime: Runtime,
    /// The path this Core was started from. A Handoff executes whatever
    /// binary is at this path at that moment.
    exe: PathBuf,
    lock: File,
    kq: Kqueue,
    listener: UnixListener,
    sources: HashMap<RawFd, Source>,
    clients: HashMap<RawFd, Client>,
    terminals: BTreeMap<u32, Terminal>,
    by_pid: HashMap<Pid, u32>,
    next_id: u32,
    stopping: bool,
}

impl Core {
    fn start(runtime: Runtime) -> io::Result<Option<Self>> {
        std::fs::create_dir_all(&runtime.dir)?;
        std::fs::set_permissions(&runtime.dir, std::fs::Permissions::from_mode(0o700))?;
        let lock = File::options().create(true).truncate(false).write(true).open(runtime.lock())?;
        if !sys::try_lock(&lock)? {
            return Ok(None);
        }
        // Holding the lock, any socket left behind belongs to a dead Core.
        match std::fs::remove_file(runtime.socket()) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
            _ => {}
        }
        let listener = UnixListener::bind(runtime.socket())?;
        listener.set_nonblocking(true)?;
        std::fs::write(runtime.pid_file(), std::process::id().to_string())?;
        let mut core = Core::new(runtime, lock, listener, 1)?;
        let fd = core.listener.as_raw_fd();
        core.watch_read(fd, Source::Listener)?;
        Ok(Some(core))
    }

    fn new(runtime: Runtime, lock: File, listener: UnixListener, next_id: u32) -> io::Result<Self> {
        let exe = std::env::current_exe()?;
        let exe = if exe.is_absolute() { exe } else { std::env::current_dir()?.join(exe) };
        Ok(Core {
            runtime,
            exe,
            lock,
            kq: Kqueue::new()?,
            listener,
            sources: HashMap::new(),
            clients: HashMap::new(),
            terminals: BTreeMap::new(),
            by_pid: HashMap::new(),
            next_id,
            stopping: false,
        })
    }

    fn serve(mut self) -> io::Result<()> {
        let mut events = [Kevent { ident: 0, filter: 0, flags: 0, fflags: 0, data: 0, udata: 0 }; 64];
        while !self.stopping {
            let n = self.kq.wait(&mut events, None)?;
            for ev in &events[..n] {
                self.handle(ev)?;
            }
        }
        self.stop();
        Ok(())
    }

    fn handle(&mut self, ev: &Kevent) -> io::Result<()> {
        match ev.filter {
            sys::EVFILT_PROC => self.exited(ev.ident as Pid, ev.data as i32),
            sys::EVFILT_READ => match self.sources.get(&(ev.ident as RawFd)).copied() {
                Some(Source::Listener) => self.accept()?,
                Some(Source::Client) => self.read_client(ev.ident as RawFd),
                Some(Source::Terminal(id)) => self.read_terminal(id),
                None => {}
            },
            sys::EVFILT_WRITE => match self.sources.get(&(ev.ident as RawFd)).copied() {
                Some(Source::Client) => self.flush(ev.ident as RawFd),
                Some(Source::Terminal(id)) => self.flush_input(id),
                _ => {}
            },
            _ => {}
        }
        Ok(())
    }

    fn watch_read(&mut self, fd: RawFd, source: Source) -> io::Result<()> {
        self.kq.change(fd as usize, sys::EVFILT_READ, sys::EV_ADD, 0)?;
        self.sources.insert(fd, source);
        Ok(())
    }

    fn unwatch_read(&mut self, fd: RawFd) {
        let _ = self.kq.change(fd as usize, sys::EVFILT_READ, sys::EV_DELETE, 0);
        self.sources.remove(&fd);
    }

    fn accept(&mut self) -> io::Result<()> {
        loop {
            match self.listener.accept() {
                Ok((stream, _)) => {
                    stream.set_nonblocking(true)?;
                    let fd = stream.as_raw_fd();
                    self.watch_read(fd, Source::Client)?;
                    self.clients.insert(fd, Client { stream, inbox: Vec::new(), outbox: Vec::new() });
                }
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => return Ok(()),
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                Err(e) => return Err(e),
            }
        }
    }

    fn read_client(&mut self, fd: RawFd) {
        let Some(client) = self.clients.get_mut(&fd) else { return };
        let mut open = true;
        let mut buf = [0; 16 << 10];
        loop {
            match client.stream.read(&mut buf) {
                Ok(0) => {
                    open = false;
                    break;
                }
                Ok(n) => client.inbox.extend_from_slice(&buf[..n]),
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => break,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                Err(_) => {
                    open = false;
                    break;
                }
            }
        }
        self.serve_inbox(fd);
        if !open {
            self.drop_client(fd);
        }
    }

    /// Answers a client's requests one at a time, so that a Handoff hands
    /// over whatever requests follow it, unanswered.
    fn serve_inbox(&mut self, fd: RawFd) {
        loop {
            let Some(client) = self.clients.get_mut(&fd) else { return };
            let request = match wire::take_frame(&mut client.inbox) {
                Ok(Some(message)) => Request::decode(&message),
                Ok(None) => return,
                Err(()) => return self.drop_client(fd),
            };
            let reply = match request {
                Some(Request::Handoff) => Reply::Failed { reason: self.handoff(fd) },
                Some(request) => self.respond(fd, request),
                None => Reply::Failed { reason: "malformed request".into() },
            };
            self.send(fd, &reply);
        }
    }

    fn respond(&mut self, client: RawFd, request: Request) -> Reply {
        match request {
            Request::Open { argv, cwd } => match self.open(&argv, &cwd) {
                Ok(id) => Reply::Opened { id },
                Err(e) => Reply::Failed { reason: e.to_string() },
            },
            Request::Read { id } => match self.terminals.get(&id) {
                Some(t) => Reply::Screen { rows: t.screen.rows() },
                None => Reply::Failed { reason: format!("no terminal {id}") },
            },
            Request::Write { id, bytes } => match self.terminals.get_mut(&id) {
                Some(t) => {
                    t.input.extend_from_slice(&bytes);
                    self.flush_input(id);
                    Reply::Done
                }
                None => Reply::Failed { reason: format!("no terminal {id}") },
            },
            Request::Watch { id } => match self.terminals.get_mut(&id) {
                Some(t) if t.ended => Reply::Done,
                Some(t) => {
                    t.watchers.push(client);
                    Reply::Watching
                }
                None => Reply::Failed { reason: format!("no terminal {id}") },
            },
            Request::Shutdown => {
                self.stopping = true;
                Reply::Done
            }
            Request::Handoff => unreachable!("answered by serve_inbox"),
        }
    }

    fn send(&mut self, fd: RawFd, reply: &Reply) {
        if let Some(client) = self.clients.get_mut(&fd) {
            client.outbox.extend_from_slice(&reply.encode());
            self.flush(fd);
        }
    }

    /// Writes what a client is owed, as far as its socket takes it now.
    fn flush(&mut self, fd: RawFd) {
        let Some(client) = self.clients.get_mut(&fd) else { return };
        while !client.outbox.is_empty() {
            match client.stream.write(&client.outbox) {
                Ok(n) => {
                    client.outbox.drain(..n);
                }
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                    let _ = self.kq.change(fd as usize, sys::EVFILT_WRITE, sys::EV_ADD | sys::EV_ONESHOT, 0);
                    break;
                }
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                Err(_) => return self.drop_client(fd),
            }
        }
        if client.outbox.len() < RESUME_BELOW {
            self.resume_drained();
        }
    }

    fn drop_client(&mut self, fd: RawFd) {
        self.unwatch_read(fd);
        let _ = self.kq.change(fd as usize, sys::EVFILT_WRITE, sys::EV_DELETE, 0);
        self.clients.remove(&fd);
        for t in self.terminals.values_mut() {
            t.watchers.retain(|&w| w != fd);
        }
        self.resume_drained();
    }

    fn owed(&self, fd: RawFd) -> usize {
        self.clients.get(&fd).map_or(0, |c| c.outbox.len())
    }

    /// Resumes reading every paused Terminal whose watchers have caught up.
    fn resume_drained(&mut self) {
        let ready: Vec<u32> = self
            .terminals
            .iter()
            .filter(|(_, t)| t.paused && t.watchers.iter().all(|&w| self.owed(w) < RESUME_BELOW))
            .map(|(&id, _)| id)
            .collect();
        for id in ready {
            if let Some(t) = self.terminals.get_mut(&id) {
                t.paused = false;
                let fd = t.master.as_raw_fd();
                let _ = self.kq.change(fd as usize, sys::EVFILT_READ, sys::EV_ADD, 0);
            }
        }
    }

    fn open(&mut self, argv: &[String], cwd: &str) -> io::Result<u32> {
        let id = self.next_id;
        let env = program_env(&self.runtime, id);
        let path = argv.first().and_then(|name| find_program(name, &env)).ok_or_else(|| {
            io::Error::new(io::ErrorKind::NotFound, format!("command not found: {}", argv.first().map_or("", |s| s)))
        })?;
        let program = CString::new(path.as_os_str().as_bytes())?;
        let argv = argv.iter().map(|a| CString::new(a.as_str())).collect::<Result<Vec<_>, _>>()?;
        let envp = env.iter().map(|(k, v)| CString::new(format!("{k}={v}"))).collect::<Result<Vec<_>, _>>()?;
        let cwd = CString::new(cwd)?;
        let size = sys::Winsize { ws_row: ROWS, ws_col: COLS, ws_xpixel: 0, ws_ypixel: 0 };
        let spawned = sys::spawn_in_pty(&program, &argv, &envp, Some(&cwd), size)?;

        let fd = spawned.master.as_raw_fd();
        sys::set_nonblocking(fd)?;
        self.kq.change(spawned.pid as usize, sys::EVFILT_PROC, sys::EV_ADD, sys::NOTE_EXIT | sys::NOTE_EXITSTATUS)?;
        self.watch_read(fd, Source::Terminal(id))?;
        self.by_pid.insert(spawned.pid, id);
        self.terminals.insert(
            id,
            Terminal {
                pid: spawned.pid,
                master: spawned.master,
                cols: COLS,
                rows: ROWS,
                screen: vt::Screen::new(COLS, ROWS),
                input: Vec::new(),
                exit_status: None,
                watchers: Vec::new(),
                paused: false,
                ended: false,
            },
        );
        self.next_id += 1;
        Ok(id)
    }

    fn read_terminal(&mut self, id: u32) {
        let mut buf = [0; 64 << 10];
        loop {
            let Some(t) = self.terminals.get_mut(&id) else { return };
            if t.paused || t.ended {
                return;
            }
            match t.master.read(&mut buf) {
                Ok(0) => return self.output_ended(id),
                Ok(n) => {
                    t.screen.feed(&buf[..n]);
                    if t.watchers.is_empty() {
                        continue;
                    }
                    let frame = Reply::Output { bytes: buf[..n].to_vec() }.encode();
                    let watchers = t.watchers.clone();
                    for &fd in &watchers {
                        if let Some(client) = self.clients.get_mut(&fd) {
                            client.outbox.extend_from_slice(&frame);
                        }
                        self.flush(fd);
                    }
                    if watchers.iter().any(|&w| self.owed(w) > PAUSE_ABOVE) {
                        self.pause(id);
                    }
                }
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => return,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                // EIO: every process has closed its side of the terminal.
                Err(_) => return self.output_ended(id),
            }
        }
    }

    fn pause(&mut self, id: u32) {
        if let Some(t) = self.terminals.get_mut(&id) {
            t.paused = true;
            let fd = t.master.as_raw_fd();
            let _ = self.kq.change(fd as usize, sys::EVFILT_READ, sys::EV_DELETE, 0);
        }
    }

    /// The terminal will never carry output again: tell its watchers.
    fn output_ended(&mut self, id: u32) {
        let Some(t) = self.terminals.get_mut(&id) else { return };
        t.ended = true;
        let fd = t.master.as_raw_fd();
        let _ = self.kq.change(fd as usize, sys::EVFILT_READ, sys::EV_DELETE, 0);
        for fd in std::mem::take(&mut t.watchers) {
            self.send(fd, &Reply::Done);
        }
    }

    /// Gives the program as much of its pending input as it takes now.
    fn flush_input(&mut self, id: u32) {
        let Some(t) = self.terminals.get_mut(&id) else { return };
        while !t.input.is_empty() {
            match t.master.write(&t.input) {
                Ok(n) => {
                    t.input.drain(..n);
                }
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                    let fd = t.master.as_raw_fd();
                    let _ = self.kq.change(fd as usize, sys::EVFILT_WRITE, sys::EV_ADD | sys::EV_ONESHOT, 0);
                    return;
                }
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                // The program is gone; what it never read goes with it.
                Err(_) => {
                    t.input.clear();
                    return;
                }
            }
        }
    }

    fn exited(&mut self, pid: Pid, status: i32) {
        sys::reap(pid);
        if let Some(id) = self.by_pid.remove(&pid) {
            if let Some(t) = self.terminals.get_mut(&id) {
                t.exit_status = Some(status);
            }
        }
    }

    /// Hands everything to the binary now at `self.exe`, in this same
    /// process. Returns only if the Handoff did not happen, with the reason;
    /// the running version then simply carries on.
    fn handoff(&mut self, requester: RawFd) -> String {
        let state = self.state(requester).encode();
        let mut file = match self.state_file(&state) {
            Ok(file) => file,
            Err(e) => return format!("could not write the handoff state: {e}"),
        };
        if let Err(reason) = self.check_next_version(&file) {
            return reason;
        }
        if let Err(e) = file.rewind() {
            return format!("could not rewind the handoff state: {e}");
        }
        let inherited = self.inherited_fds(file.as_raw_fd());
        for &fd in &inherited {
            let _ = sys::set_cloexec(fd, false);
        }
        let error = Command::new(&self.exe).arg("core").env(HANDOFF_VAR, file.as_raw_fd().to_string()).exec();
        for &fd in &inherited {
            let _ = sys::set_cloexec(fd, true);
        }
        format!("could not start the new version: {error}")
    }

    fn state(&self, requester: RawFd) -> State {
        State {
            next_id: self.next_id,
            listener: self.listener.as_raw_fd(),
            lock: self.lock.as_raw_fd(),
            requester,
            terminals: self
                .terminals
                .iter()
                .map(|(&id, t)| TerminalState {
                    id,
                    pid: t.pid,
                    master: t.master.as_raw_fd(),
                    cols: t.cols,
                    rows: t.rows,
                    exit_status: t.exit_status,
                    paused: t.paused,
                    ended: t.ended,
                    watchers: t.watchers.clone(),
                    input: t.input.clone(),
                    screen: t.screen.snapshot(),
                })
                .collect(),
            clients: self
                .clients
                .iter()
                .map(|(&fd, c)| ClientState { fd, inbox: c.inbox.clone(), outbox: c.outbox.clone() })
                .collect(),
        }
    }

    /// Writes the state to a file nobody else can open: it is unlinked as
    /// soon as it exists, and lives on only through its descriptor.
    fn state_file(&self, state: &[u8]) -> io::Result<File> {
        let path = self.runtime.dir.join(format!("handoff-{}", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let mut file = File::options().read(true).write(true).create_new(true).open(&path)?;
        std::fs::remove_file(&path)?;
        file.write_all(state)?;
        file.rewind()?;
        Ok(file)
    }

    /// Asks the next version whether it can take the state over. Once exec
    /// succeeds there is nothing to fall back to, so this is the last moment
    /// a Handoff can still be refused safely.
    fn check_next_version(&self, state: &File) -> Result<(), String> {
        let stdin = state.try_clone().map_err(|e| e.to_string())?;
        let mut child = Command::new(&self.exe)
            .args(["core", "--check-handoff"])
            .stdin(stdin)
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("could not run the new version: {e}"))?;
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            match child.try_wait() {
                Ok(Some(status)) if status.success() => return Ok(()),
                Ok(Some(_)) => {
                    let mut why = String::new();
                    if let Some(mut stderr) = child.stderr.take() {
                        let _ = stderr.read_to_string(&mut why);
                    }
                    return Err(format!("the new version refused the handoff: {}", why.trim()));
                }
                Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(1)),
                _ => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err("the new version did not answer in time".into());
                }
            }
        }
    }

    fn inherited_fds(&self, state: RawFd) -> Vec<RawFd> {
        let mut fds = vec![state, self.listener.as_raw_fd(), self.lock.as_raw_fd()];
        fds.extend(self.terminals.values().map(|t| t.master.as_raw_fd()));
        fds.extend(self.clients.keys());
        fds
    }

    /// Starts this version from the state its previous version handed down
    /// through `fd`, adopting every open file the state names.
    fn restore(runtime: Runtime, fd: RawFd) -> io::Result<Self> {
        let mut bytes = Vec::new();
        File::from(sys::adopt(fd)?).read_to_end(&mut bytes)?;
        let state = State::decode(&bytes).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;

        let lock = File::from(adopt(state.lock)?);
        let listener = UnixListener::from(adopt(state.listener)?);
        let mut core = Core::new(runtime, lock, listener, state.next_id)?;
        let fd = core.listener.as_raw_fd();
        core.watch_read(fd, Source::Listener)?;

        for t in state.terminals {
            let master = File::from(adopt(t.master)?);
            let mut screen = vt::Screen::new(t.cols, t.rows);
            screen.feed(&t.screen);
            let mut exit_status = t.exit_status;
            if exit_status.is_none() {
                let watched =
                    core.kq.change(t.pid as usize, sys::EVFILT_PROC, sys::EV_ADD, sys::NOTE_EXIT | sys::NOTE_EXITSTATUS);
                // A program that exited during the Handoff is still waiting
                // to be reaped by this process, its parent.
                match sys::reap(t.pid) {
                    Some(status) => exit_status = Some(status),
                    None if watched.is_ok() => {
                        core.by_pid.insert(t.pid, t.id);
                    }
                    None => {}
                }
            }
            let fd = master.as_raw_fd();
            if t.paused || t.ended {
                core.sources.insert(fd, Source::Terminal(t.id));
            } else {
                core.watch_read(fd, Source::Terminal(t.id))?;
            }
            let terminal = Terminal {
                pid: t.pid,
                master,
                cols: t.cols,
                rows: t.rows,
                screen,
                input: t.input,
                exit_status,
                watchers: t.watchers,
                paused: t.paused,
                ended: t.ended,
            };
            core.terminals.insert(t.id, terminal);
            core.flush_input(t.id);
        }
        for c in state.clients {
            let stream = UnixStream::from(adopt(c.fd)?);
            core.watch_read(c.fd, Source::Client)?;
            core.clients.insert(c.fd, Client { stream, inbox: c.inbox, outbox: c.outbox });
            core.flush(c.fd);
        }
        core.send(state.requester, &Reply::Done);
        let fds: Vec<RawFd> = core.clients.keys().copied().collect();
        for fd in fds {
            core.serve_inbox(fd);
        }
        Ok(core)
    }

    /// Hangs up every Terminal, as closing it would, and leaves.
    fn stop(&mut self) {
        for t in self.terminals.values().filter(|t| t.exit_status.is_none()) {
            let _ = sys::signal_group(t.pid, sys::SIGHUP);
            let _ = sys::signal_group(t.pid, sys::SIGCONT);
        }
        let _ = std::fs::remove_file(self.runtime.socket());
        let _ = std::fs::remove_file(self.runtime.pid_file());
    }
}

/// Adopts an inherited descriptor and marks it to close on any later exec,
/// so that programs started from now on never inherit it.
fn adopt(fd: RawFd) -> io::Result<OwnedFd> {
    let owned = sys::adopt(fd)?;
    sys::set_cloexec(fd, true)?;
    Ok(owned)
}

/// The environment a program starts with: the Core's own, minus what would
/// make the program believe it runs inside another multiplexer or over SSH
/// (Codex, for one, then stops reporting its Status), plus what tells it
/// where it is.
fn program_env(runtime: &Runtime, id: u32) -> Vec<(String, String)> {
    const FOREIGN: [&str; 8] =
        ["TMUX", "TMUX_PANE", "STY", "SSH_TTY", "SSH_CONNECTION", "SSH_CLIENT", "WINDOWID", "TERM_SESSION_ID"];
    const FOREIGN_PREFIXES: [&str; 7] = ["ZELLIJ", "HERDR", "REX_", "WEZTERM", "KITTY_", "GHOSTTY", "ITERM"];
    const OURS: [&str; 4] = ["TERM", "COLORTERM", "TERM_PROGRAM", "TERM_PROGRAM_VERSION"];
    let mut env: Vec<(String, String)> = std::env::vars()
        .filter(|(k, _)| !FOREIGN.contains(&k.as_str()) && !OURS.contains(&k.as_str()))
        .filter(|(k, _)| !FOREIGN_PREFIXES.iter().any(|p| k.starts_with(p)) && !k.starts_with("MOONSHIP_"))
        .collect();
    env.push(("TERM".into(), "xterm-256color".into()));
    env.push(("COLORTERM".into(), "truecolor".into()));
    env.push(("TERM_PROGRAM".into(), "Moonship".into()));
    env.push(("TERM_PROGRAM_VERSION".into(), env!("CARGO_PKG_VERSION").into()));
    env.push(("MOONSHIP_RUNTIME_DIR".into(), runtime.dir.display().to_string()));
    env.push(("MOONSHIP_TERMINAL".into(), id.to_string()));
    env
}

/// Resolves a command name the way a shell would, using the program's PATH.
fn find_program(name: &str, env: &[(String, String)]) -> Option<PathBuf> {
    if name.contains('/') {
        return Some(PathBuf::from(name));
    }
    let path = env.iter().find(|(k, _)| k == "PATH").map_or("/usr/bin:/bin", |(_, v)| v.as_str());
    path.split(':').map(|dir| Path::new(dir).join(name)).find(|p| {
        p.metadata().is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
    })
}
