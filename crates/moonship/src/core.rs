//! The Core: keeps every Terminal's screen and serves the `moonship` command
//! over a Unix socket. The Keeper holds the Terminals themselves, so a Core
//! can die, or hand off to its next version, without any program noticing
//! (ADR-0005). One thread, one kernel event queue.

use crate::handoff::{ClientState, State, TerminalState};
use crate::keeper::{KEEPER_FD_VAR, LISTENER_FD_VAR};
use crate::link::{Held, ToCore, ToKeeper};
use crate::runtime::Runtime;
use crate::sys::{self, Kevent, Kqueue, Pid};
use crate::wire::{self, Reply, Request};
use std::collections::{BTreeMap, HashMap};
use std::fs::File;
use std::io::{self, Read, Seek, Write};
use std::os::fd::{AsRawFd, OwnedFd, RawFd};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const COLS: u16 = 80;
const ROWS: u16 = 24;

/// A watcher owed more than this pauses its Terminal, so the program waits
/// instead of anything being dropped. The Terminal resumes once every
/// watcher is owed less than `RESUME_BELOW`.
const PAUSE_ABOVE: usize = 1 << 20;
const RESUME_BELOW: usize = 256 << 10;

/// How much output a Terminal receives between checkpoints. A Core that
/// dies replays at most about this much per Terminal.
const CHECKPOINT_EVERY: u64 = 1 << 20;

/// The variable through which a Core finds the state its previous version
/// handed down.
pub const HANDOFF_VAR: &str = "MOONSHIP_HANDOFF";

pub fn run() -> io::Result<()> {
    let runtime = Runtime::locate();
    let core = match std::env::var(HANDOFF_VAR) {
        Ok(fd) => Core::restore(runtime, parse_fd(&fd)?)?,
        Err(_) => Core::start(runtime)?,
    };
    core.serve()
}

fn parse_fd(value: &str) -> io::Result<RawFd> {
    value.parse().map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, format!("not a descriptor: {value}")))
}

fn inherited(var: &str) -> io::Result<OwnedFd> {
    let value = std::env::var(var).map_err(|_| io::Error::new(io::ErrorKind::NotFound, format!("{var} is not set")))?;
    adopt(parse_fd(&value)?)
}

struct Terminal {
    pid: Pid,
    cols: u16,
    rows: u16,
    screen: vt::Screen,
    received: u64,
    checkpointed: u64,
    exit_status: Option<i32>,
    watchers: Vec<RawFd>,
    /// Clients waiting for the program to exit.
    waiters: Vec<RawFd>,
    /// The Keeper was asked to stop reading it until its watchers catch up.
    paused: bool,
    /// No process holds it open any more.
    ended: bool,
}

/// A socket with what is half read and what is still owed.
struct Peer {
    stream: UnixStream,
    inbox: Vec<u8>,
    outbox: Vec<u8>,
}

impl Peer {
    fn new(stream: UnixStream) -> Self {
        Peer { stream, inbox: Vec::new(), outbox: Vec::new() }
    }

    /// Reads all that is available; `false` once the other side has gone.
    fn receive(&mut self) -> bool {
        let mut buf = [0; 64 << 10];
        loop {
            match self.stream.read(&mut buf) {
                Ok(0) => return false,
                Ok(n) => self.inbox.extend_from_slice(&buf[..n]),
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => return true,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                Err(_) => return false,
            }
        }
    }

    /// Writes what is owed as far as the socket takes it now: `Ok(true)` if
    /// something is left, `Err` if the other side has gone.
    fn send(&mut self) -> io::Result<bool> {
        while !self.outbox.is_empty() {
            match self.stream.write(&self.outbox) {
                Ok(n) => {
                    self.outbox.drain(..n);
                }
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => return Ok(true),
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                Err(e) => return Err(e),
            }
        }
        Ok(false)
    }
}

/// What a watched file descriptor belongs to.
#[derive(Clone, Copy)]
enum Source {
    Listener,
    Client,
    Keeper,
}

struct Core {
    runtime: Runtime,
    /// The path this Core was started from. A Handoff executes whatever
    /// binary is at this path at that moment.
    exe: PathBuf,
    kq: Kqueue,
    listener: UnixListener,
    keeper: Peer,
    sources: HashMap<RawFd, Source>,
    clients: HashMap<RawFd, Peer>,
    terminals: BTreeMap<u32, Terminal>,
    next_id: u32,
    stopping: bool,
}

impl Core {
    /// Starts a Core under its Keeper, rebuilding every screen from what the
    /// Keeper holds before serving anyone, so that no client ever finds a
    /// Terminal missing.
    fn start(runtime: Runtime) -> io::Result<Self> {
        let mut keeper = UnixStream::from(inherited(KEEPER_FD_VAR)?);
        let listener = UnixListener::from(inherited(LISTENER_FD_VAR)?);
        let hello = ToCore::decode(&wire::receive(&mut keeper)?);
        let Some(ToCore::Hello { next_id, terminals }) = hello else {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "the Keeper did not say hello"));
        };
        keeper.set_nonblocking(true)?;
        std::fs::write(runtime.pid_file(), std::process::id().to_string())?;
        let mut core = Core::new(runtime, listener, Peer::new(keeper), next_id)?;
        for held in terminals {
            core.terminals.insert(held.id, rebuild(held));
        }
        Ok(core)
    }

    fn new(runtime: Runtime, listener: UnixListener, keeper: Peer, next_id: u32) -> io::Result<Self> {
        let exe = std::env::current_exe()?;
        let exe = if exe.is_absolute() { exe } else { std::env::current_dir()?.join(exe) };
        let mut core = Core {
            runtime,
            exe,
            kq: Kqueue::new()?,
            listener,
            keeper,
            sources: HashMap::new(),
            clients: HashMap::new(),
            terminals: BTreeMap::new(),
            next_id,
            stopping: false,
        };
        core.watch(core.listener.as_raw_fd(), Source::Listener)?;
        core.watch(core.keeper.stream.as_raw_fd(), Source::Keeper)?;
        Ok(core)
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
        let fd = ev.ident as RawFd;
        match (ev.filter, self.sources.get(&fd).copied()) {
            (sys::EVFILT_READ, Some(Source::Listener)) => self.accept()?,
            (sys::EVFILT_READ, Some(Source::Client)) => self.read_client(fd),
            (sys::EVFILT_READ, Some(Source::Keeper)) => self.read_keeper(),
            (sys::EVFILT_WRITE, Some(Source::Client)) => self.flush(fd),
            (sys::EVFILT_WRITE, Some(Source::Keeper)) => self.flush_keeper(),
            _ => {}
        }
        Ok(())
    }

    fn watch(&mut self, fd: RawFd, source: Source) -> io::Result<()> {
        self.kq.change(fd as usize, sys::EVFILT_READ, sys::EV_ADD, 0)?;
        self.sources.insert(fd, source);
        Ok(())
    }

    fn accept(&mut self) -> io::Result<()> {
        loop {
            match self.listener.accept() {
                Ok((stream, _)) => {
                    stream.set_nonblocking(true)?;
                    let fd = stream.as_raw_fd();
                    self.watch(fd, Source::Client)?;
                    self.clients.insert(fd, Peer::new(stream));
                }
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => return Ok(()),
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                Err(e) => return Err(e),
            }
        }
    }

    fn read_client(&mut self, fd: RawFd) {
        let Some(client) = self.clients.get_mut(&fd) else { return };
        let open = client.receive();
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
                Some(Request::Handoff) => Some(Reply::Failed { reason: self.handoff(fd) }),
                Some(Request::Wait { id }) => self.wait(fd, id),
                Some(request) => Some(self.respond(fd, request)),
                None => Some(Reply::Failed { reason: "malformed request".into() }),
            };
            if let Some(reply) = reply {
                self.send(fd, &reply);
            }
        }
    }

    fn respond(&mut self, client: RawFd, request: Request) -> Reply {
        match request {
            Request::Open { argv, cwd } => match self.open(&argv, &cwd) {
                Ok(id) => Reply::Opened { id },
                Err(e) => Reply::Failed { reason: e.to_string() },
            },
            Request::Read { id, history } => match self.terminals.get(&id) {
                Some(t) if history => Reply::Screen { rows: [t.screen.history(), t.screen.rows()].concat() },
                Some(t) => Reply::Screen { rows: t.screen.rows() },
                None => Reply::Failed { reason: format!("no terminal {id}") },
            },
            Request::Write { id, bytes } if self.terminals.contains_key(&id) => {
                self.to_keeper(&ToKeeper::Input { id, bytes });
                Reply::Done
            }
            Request::Watch { id } => match self.terminals.get_mut(&id) {
                Some(t) if t.ended => Reply::Done,
                Some(t) => {
                    t.watchers.push(client);
                    Reply::Watching
                }
                None => Reply::Failed { reason: format!("no terminal {id}") },
            },
            Request::Write { id, .. } => Reply::Failed { reason: format!("no terminal {id}") },
            Request::Shutdown => {
                self.stopping = true;
                Reply::Done
            }
            Request::Handoff | Request::Wait { .. } => unreachable!("answered by serve_inbox"),
        }
    }

    /// Answers at once if the program has exited; otherwise answers when it
    /// does, and `None` now.
    fn wait(&mut self, client: RawFd, id: u32) -> Option<Reply> {
        match self.terminals.get_mut(&id) {
            Some(Terminal { exit_status: Some(status), .. }) => Some(Reply::Exited { status: *status }),
            Some(t) => {
                t.waiters.push(client);
                None
            }
            None => Some(Reply::Failed { reason: format!("no terminal {id}") }),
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
        match client.send() {
            Ok(left) => {
                if left {
                    let _ = self.kq.change(fd as usize, sys::EVFILT_WRITE, sys::EV_ADD | sys::EV_ONESHOT, 0);
                }
                if client.outbox.len() < RESUME_BELOW {
                    self.resume_drained();
                }
            }
            Err(_) => self.drop_client(fd),
        }
    }

    fn drop_client(&mut self, fd: RawFd) {
        let _ = self.kq.change(fd as usize, sys::EVFILT_READ, sys::EV_DELETE, 0);
        let _ = self.kq.change(fd as usize, sys::EVFILT_WRITE, sys::EV_DELETE, 0);
        self.sources.remove(&fd);
        self.clients.remove(&fd);
        for t in self.terminals.values_mut() {
            t.watchers.retain(|&w| w != fd);
            t.waiters.retain(|&w| w != fd);
        }
        self.resume_drained();
    }

    fn owed(&self, fd: RawFd) -> usize {
        self.clients.get(&fd).map_or(0, |c| c.outbox.len())
    }

    /// Resumes every paused Terminal whose watchers have caught up.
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
            }
            self.to_keeper(&ToKeeper::Resume { id });
        }
    }

    fn to_keeper(&mut self, message: &ToKeeper) {
        self.keeper.outbox.extend_from_slice(&message.encode());
        self.flush_keeper();
    }

    fn flush_keeper(&mut self) {
        match self.keeper.send() {
            Ok(true) => {
                let fd = self.keeper.stream.as_raw_fd() as usize;
                let _ = self.kq.change(fd, sys::EVFILT_WRITE, sys::EV_ADD | sys::EV_ONESHOT, 0);
            }
            Ok(false) => {}
            // Without its Keeper a Core has nothing left to serve.
            Err(_) => self.stopping = true,
        }
    }

    fn read_keeper(&mut self) {
        if !self.keeper.receive() {
            self.stopping = true; // the Keeper is gone, and every Terminal with it
        }
        loop {
            match wire::take_frame(&mut self.keeper.inbox) {
                Ok(Some(message)) => match ToCore::decode(&message) {
                    Some(message) => self.heard(message),
                    None => eprintln!("moonship core: ignored a malformed message from the Keeper"),
                },
                Ok(None) => return,
                Err(()) => {
                    eprintln!("moonship core: the Keeper sent an oversized frame");
                    self.stopping = true;
                    return;
                }
            }
        }
    }

    fn heard(&mut self, message: ToCore) {
        match message {
            ToCore::Output { id, bytes } => self.output(id, bytes),
            ToCore::Ended { id } => self.output_ended(id),
            ToCore::Exited { id, status } => {
                let Some(t) = self.terminals.get_mut(&id) else { return };
                t.exit_status = Some(status);
                for fd in std::mem::take(&mut t.waiters) {
                    self.send(fd, &Reply::Exited { status });
                }
            }
            ToCore::Opened { id, pid } => {
                if let Some(t) = self.terminals.get_mut(&id) {
                    t.pid = pid;
                }
            }
            ToCore::OpenFailed { id, reason } => {
                if let Some(t) = self.terminals.get_mut(&id) {
                    t.screen.feed(format!("moonship: {reason}\r\n").as_bytes());
                }
                self.output_ended(id);
            }
            ToCore::Hello { .. } => {}
        }
    }

    fn output(&mut self, id: u32, bytes: Vec<u8>) {
        let Some(t) = self.terminals.get_mut(&id) else { return };
        t.screen.feed(&bytes);
        t.received += bytes.len() as u64;
        let checkpoint = (t.received - t.checkpointed >= CHECKPOINT_EVERY).then(|| {
            t.checkpointed = t.received;
            ToKeeper::Checkpoint { id, upto: t.received, screen: t.screen.snapshot() }
        });
        let watchers = t.watchers.clone();
        if !watchers.is_empty() {
            let frame = Reply::Output { bytes }.encode();
            for &fd in &watchers {
                if let Some(client) = self.clients.get_mut(&fd) {
                    client.outbox.extend_from_slice(&frame);
                }
                self.flush(fd);
            }
            let behind = watchers.iter().any(|&w| self.owed(w) > PAUSE_ABOVE);
            if let Some(t) = self.terminals.get_mut(&id).filter(|t| behind && !t.paused) {
                t.paused = true;
                self.to_keeper(&ToKeeper::Pause { id });
            }
        }
        if let Some(checkpoint) = checkpoint {
            self.to_keeper(&checkpoint);
        }
    }

    /// The Terminal will never carry output again: tell its watchers.
    fn output_ended(&mut self, id: u32) {
        let Some(t) = self.terminals.get_mut(&id) else { return };
        t.ended = true;
        for fd in std::mem::take(&mut t.watchers) {
            self.send(fd, &Reply::Done);
        }
    }

    fn open(&mut self, argv: &[String], cwd: &str) -> io::Result<u32> {
        let id = self.next_id;
        let env = program_env(&self.runtime, id);
        let path = argv.first().and_then(|name| find_program(name, &env)).ok_or_else(|| {
            io::Error::new(io::ErrorKind::NotFound, format!("command not found: {}", argv.first().map_or("", |s| s)))
        })?;
        let program = path.to_str().ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "path is not UTF-8"))?;
        self.to_keeper(&ToKeeper::Open {
            id,
            program: program.to_owned(),
            argv: argv.to_vec(),
            env: env.iter().map(|(k, v)| format!("{k}={v}")).collect(),
            cwd: cwd.to_owned(),
            cols: COLS,
            rows: ROWS,
        });
        self.terminals.insert(
            id,
            Terminal {
                pid: 0,
                cols: COLS,
                rows: ROWS,
                screen: vt::Screen::new(COLS, ROWS),
                received: 0,
                checkpointed: 0,
                exit_status: None,
                watchers: Vec::new(),
                waiters: Vec::new(),
                paused: false,
                ended: false,
            },
        );
        self.next_id += 1;
        Ok(id)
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
            keeper: self.keeper.stream.as_raw_fd(),
            keeper_inbox: self.keeper.inbox.clone(),
            keeper_outbox: self.keeper.outbox.clone(),
            requester,
            terminals: self
                .terminals
                .iter()
                .map(|(&id, t)| TerminalState {
                    id,
                    pid: t.pid,
                    cols: t.cols,
                    rows: t.rows,
                    exit_status: t.exit_status,
                    paused: t.paused,
                    ended: t.ended,
                    watchers: t.watchers.clone(),
                    waiters: t.waiters.clone(),
                    received: t.received,
                    checkpointed: t.checkpointed,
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
        let mut fds = vec![state, self.listener.as_raw_fd(), self.keeper.stream.as_raw_fd()];
        fds.extend(self.clients.keys());
        fds
    }

    /// Starts this version from the state its previous version handed down
    /// through `fd`, adopting every open file the state names.
    fn restore(runtime: Runtime, fd: RawFd) -> io::Result<Self> {
        let mut bytes = Vec::new();
        File::from(sys::adopt(fd)?).read_to_end(&mut bytes)?;
        let state = State::decode(&bytes).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;

        let listener = UnixListener::from(adopt(state.listener)?);
        let mut keeper = Peer::new(UnixStream::from(adopt(state.keeper)?));
        keeper.inbox = state.keeper_inbox;
        keeper.outbox = state.keeper_outbox;
        let mut core = Core::new(runtime, listener, keeper, state.next_id)?;
        for t in state.terminals {
            let mut screen = vt::Screen::new(t.cols, t.rows);
            screen.feed(&t.screen);
            let terminal = Terminal {
                pid: t.pid,
                cols: t.cols,
                rows: t.rows,
                screen,
                received: t.received,
                checkpointed: t.checkpointed,
                exit_status: t.exit_status,
                watchers: t.watchers,
                waiters: t.waiters,
                paused: t.paused,
                ended: t.ended,
            };
            core.terminals.insert(t.id, terminal);
        }
        for c in state.clients {
            let mut peer = Peer::new(UnixStream::from(adopt(c.fd)?));
            peer.inbox = c.inbox;
            peer.outbox = c.outbox;
            core.watch(c.fd, Source::Client)?;
            core.clients.insert(c.fd, peer);
            core.flush(c.fd);
        }
        core.flush_keeper();
        core.send(state.requester, &Reply::Done);
        core.read_keeper();
        let fds: Vec<RawFd> = core.clients.keys().copied().collect();
        for fd in fds {
            core.serve_inbox(fd);
        }
        Ok(core)
    }

    /// Asks the Keeper to hang up every Terminal, and leaves.
    fn stop(&mut self) {
        self.keeper.outbox.extend_from_slice(&ToKeeper::Shutdown.encode());
        // Last words are written patiently, but never for ever.
        for peer in self.clients.values_mut().chain([&mut self.keeper]) {
            let _ = peer.stream.set_nonblocking(false);
            let _ = peer.stream.set_write_timeout(Some(Duration::from_secs(1)));
            let _ = peer.stream.write_all(&peer.outbox);
        }
        let _ = std::fs::remove_file(self.runtime.pid_file());
    }
}

/// A Terminal's screen rebuilt exactly: the Keeper's checkpoint, then every
/// byte of output since.
fn rebuild(held: Held) -> Terminal {
    let mut screen = vt::Screen::new(held.cols, held.rows);
    screen.feed(&held.checkpoint);
    screen.feed(&held.since);
    let received = held.upto + held.since.len() as u64;
    Terminal {
        pid: held.pid,
        cols: held.cols,
        rows: held.rows,
        screen,
        received,
        checkpointed: held.upto,
        exit_status: held.exit_status,
        watchers: Vec::new(),
        waiters: Vec::new(),
        paused: false,
        ended: held.ended,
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
