//! The Core: runs every Terminal, keeps its screen, and serves the `moonship`
//! command over a Unix socket. One thread, one kernel event queue.

use crate::runtime::Runtime;
use crate::sys::{self, Kevent, Kqueue, Pid};
use crate::wire::{self, Reply, Request};
use std::collections::{BTreeMap, HashMap};
use std::ffi::CString;
use std::fs::File;
use std::io::{self, Read, Write};
use std::os::fd::{AsRawFd, RawFd};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};

const COLS: u16 = 80;
const ROWS: u16 = 24;

pub fn run() -> io::Result<()> {
    let runtime = Runtime::locate();
    let Some(core) = Core::start(runtime)? else {
        return Ok(()); // another Core already serves this runtime directory
    };
    core.serve()
}

struct Terminal {
    pid: Pid,
    master: File,
    screen: vt::Screen,
    /// Input the program has not taken yet.
    input: Vec<u8>,
    exit_status: Option<i32>,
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
    _lock: File,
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

        let kq = Kqueue::new()?;
        let mut core = Core {
            runtime,
            _lock: lock,
            kq,
            listener,
            sources: HashMap::new(),
            clients: HashMap::new(),
            terminals: BTreeMap::new(),
            by_pid: HashMap::new(),
            next_id: 1,
            stopping: false,
        };
        let fd = core.listener.as_raw_fd();
        core.watch_read(fd, Source::Listener)?;
        Ok(Some(core))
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
        let mut open = true;
        let mut requests = Vec::new();
        if let Some(client) = self.clients.get_mut(&fd) {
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
            loop {
                match wire::take_frame(&mut client.inbox) {
                    Ok(Some(message)) => requests.push(Request::decode(&message)),
                    Ok(None) => break,
                    Err(()) => {
                        open = false;
                        break;
                    }
                }
            }
        }
        for request in requests {
            let reply = match request {
                Some(request) => self.respond(request),
                None => Reply::Failed { reason: "malformed request".into() },
            };
            self.send(fd, &reply);
        }
        if !open {
            self.drop_client(fd);
        }
    }

    fn respond(&mut self, request: Request) -> Reply {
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
            Request::Shutdown => {
                self.stopping = true;
                Reply::Done
            }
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
                    return;
                }
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                Err(_) => {
                    self.drop_client(fd);
                    return;
                }
            }
        }
    }

    fn drop_client(&mut self, fd: RawFd) {
        self.unwatch_read(fd);
        let _ = self.kq.change(fd as usize, sys::EVFILT_WRITE, sys::EV_DELETE, 0);
        self.clients.remove(&fd);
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
                screen: vt::Screen::new(COLS, ROWS),
                input: Vec::new(),
                exit_status: None,
            },
        );
        self.next_id += 1;
        Ok(id)
    }

    fn read_terminal(&mut self, id: u32) {
        let Some(t) = self.terminals.get_mut(&id) else { return };
        let mut buf = [0; 64 << 10];
        loop {
            match t.master.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => t.screen.feed(&buf[..n]),
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => return,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                // EIO: every process has closed its side of the terminal.
                Err(_) => break,
            }
        }
        let fd = t.master.as_raw_fd();
        self.unwatch_read(fd);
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
