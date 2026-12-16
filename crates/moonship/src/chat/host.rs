//! The program in the tab: one loop over its socket and clients, the
//! Terminal's keys, the driver's pipes and the clocks. Nothing here
//! blocks but the wait; the Terminal's transcript is written as items
//! become whole.

use super::drive::Driver;
use super::js::J;
use super::show::Show;
use super::talk::{Talk, Who};
use crate::sys::{self, Kevent, Kqueue};
use std::collections::HashMap;
use std::io::{self, Read, Write};
use std::os::fd::{AsRawFd, RawFd};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// The longest line either side may send.
pub const LINE_MAX: usize = 4 << 20;
/// What a client may owe before it is let go: it comes back and catches up.
const OWED_MAX: usize = 64 << 20;
/// How many items a client may ask for in its first part.
const LAST_MAX: usize = 500;
const EMPTY: Kevent = Kevent { ident: 0, filter: 0, flags: 0, fflags: 0, data: 0, udata: 0 };
/// How long a chat is quiet before its agent's process ends: the next
/// message resumes it. `MOONSHIP_CHAT_QUIET_MS` says otherwise, as tests do.
const QUIET: Duration = Duration::from_secs(10 * 60);

#[derive(Debug)]
struct Client {
    stream: UnixStream,
    inbox: Vec<u8>,
    outbox: Vec<u8>,
    /// Past hello: told every line from now on.
    ready: bool,
    who: Who,
    writing: bool,
}

/// The socket of Terminal `terminal`'s chat, in the private runtime folder.
pub fn socket_path(terminal: &str) -> PathBuf {
    crate::runtime::Runtime::locate().dir.join("chat").join(format!("{terminal}.sock"))
}

/// Listens at `path`: a socket of a program that has ended is taken over,
/// one that answers is not.
pub fn listen(path: &Path) -> Result<UnixListener, String> {
    let runtime = crate::runtime::Runtime::locate();
    runtime.ensure_private().map_err(|e| e.to_string())?;
    let folder = path.parent().ok_or("no folder for the socket")?;
    {
        use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
        std::fs::DirBuilder::new().recursive(true).mode(0o700).create(folder).map_err(|e| e.to_string())?;
        std::fs::set_permissions(folder, std::fs::Permissions::from_mode(0o700)).map_err(|e| e.to_string())?;
    }
    if path.exists() {
        if UnixStream::connect(path).is_ok() {
            return Err("another chat already runs in this Terminal".into());
        }
        let _ = std::fs::remove_file(path);
    }
    let listener = UnixListener::bind(path).map_err(|e| format!("could not listen at {} ({e})", path.display()))?;
    listener.set_nonblocking(true).map_err(|e| e.to_string())?;
    Ok(listener)
}

/// The Keeper this program runs under, if it does: its pid.
fn keeper() -> Option<sys::Pid> {
    let text = std::fs::read_to_string(crate::runtime::Runtime::locate().keeper_pid_file()).ok()?;
    let keeper: sys::Pid = text.trim().parse().ok()?;
    descends(std::process::id() as sys::Pid, keeper).then_some(keeper)
}

/// Whether process `pid` is `ancestor` or below it.
fn descends(pid: sys::Pid, ancestor: sys::Pid) -> bool {
    let mut at = pid;
    for _ in 0..64 {
        if at == ancestor {
            return true;
        }
        match sys::process(at) {
            Some(p) if p.parent > 1 && p.parent != at => at = p.parent,
            _ => return false,
        }
    }
    false
}

pub struct Host {
    talk: Talk,
    driver: Box<dyn Driver>,
    show: Show,
    listener: UnixListener,
    path: PathBuf,
    kq: Kqueue,
    clients: HashMap<RawFd, Client>,
    keeper: Option<sys::Pid>,
    interactive: bool,
    watched: Vec<RawFd>,
    quiet: Duration,
    /// Since when nothing works, and whether the agent has rested since.
    quiet_since: Option<Instant>,
    rested: bool,
    /// The program's own file as it was when it started: an update puts
    /// another in its place.
    exe: Option<(PathBuf, u64)>,
    /// What keeps the computer from sleeping while a turn runs.
    awake: Option<std::process::Child>,
}

fn identity(path: &Path) -> Option<u64> {
    use std::os::unix::fs::MetadataExt;
    std::fs::metadata(path).ok().map(|m| m.ino() ^ (m.dev() << 32))
}

impl Host {
    pub fn new(talk: Talk, driver: Box<dyn Driver>, show: Show, listener: UnixListener, path: PathBuf, interactive: bool) -> Result<Host, String> {
        let kq = Kqueue::new().map_err(|e| e.to_string())?;
        kq.change(listener.as_raw_fd() as usize, sys::EVFILT_READ, sys::EV_ADD, 0).map_err(|e| e.to_string())?;
        if interactive {
            kq.change(0, sys::EVFILT_READ, sys::EV_ADD, 0).map_err(|e| e.to_string())?;
        }
        let quiet = std::env::var("MOONSHIP_CHAT_QUIET_MS").ok().and_then(|ms| ms.parse().ok()).map_or(QUIET, Duration::from_millis);
        let exe = std::env::current_exe().ok().and_then(|path| Some((identity(&path)?, path))).map(|(id, path)| (path, id));
        Ok(Host {
            talk,
            driver,
            show,
            listener,
            path,
            kq,
            clients: HashMap::new(),
            keeper: keeper(),
            interactive,
            watched: Vec::new(),
            quiet,
            quiet_since: Some(Instant::now()),
            rested: false,
            exe,
            awake: None,
        })
    }

    pub fn run(mut self) -> Result<(), String> {
        let mut events = [EMPTY; 64];
        self.settle();
        loop {
            self.watch_driver();
            let rest = self.quiet_since.filter(|_| !self.rested).map(|since| since + self.quiet);
            let wake = [self.talk.wake(), self.driver.wake(), rest].into_iter().flatten().min();
            let timeout = wake.map(|at| at.saturating_duration_since(Instant::now()));
            let n = self.kq.wait(&mut events, timeout).map_err(|e| e.to_string())?;
            for event in &events[..n] {
                let fd = event.ident as RawFd;
                if fd == self.listener.as_raw_fd() {
                    self.accept();
                } else if fd == 0 && self.interactive && event.filter == sys::EVFILT_READ {
                    self.keys();
                } else if self.clients.contains_key(&fd) {
                    if event.filter == sys::EVFILT_WRITE {
                        if let Some(client) = self.clients.get_mut(&fd) {
                            client.writing = false;
                        }
                        self.flush(fd);
                    } else {
                        self.read(fd);
                    }
                } else if self.watched.contains(&fd) {
                    self.driver.ready(fd);
                }
            }
            let now = Instant::now();
            self.driver.tick(now);
            self.talk.tick(now);
            self.settle();
            if !self.rested && self.quiet_since.is_some_and(|since| now >= since + self.quiet) {
                self.rested = true;
                self.driver.rest();
                self.settle();
                self.replace_if_updated();
            }
        }
    }

    /// Quiet, and the app was updated meanwhile: the program goes on as the
    /// new one, in place, from the journal.
    fn replace_if_updated(&mut self) {
        let Some((path, id)) = &self.exe else { return };
        if identity(path).is_none_or(|now| now == *id) {
            return;
        }
        use std::ffi::CString;
        use std::os::unix::ffi::OsStrExt;
        let (Ok(program), Ok(chat)) = (CString::new(path.as_os_str().as_bytes()), CString::new(self.talk.chat.as_str())) else { return };
        let argv = [program.clone(), CString::new("chat").unwrap(), CString::new("--open").unwrap(), chat];
        let env: Vec<CString> = std::env::vars_os()
            .filter_map(|(k, v)| CString::new([k.as_bytes(), b"=", v.as_bytes()].concat()).ok())
            .collect();
        self.awake(false);
        let _ = std::fs::remove_file(&self.path);
        let error = sys::exec(&program, &argv, &env);
        // It could not: this one goes on.
        eprintln!("moonship: the update could not take over this chat ({error})");
        let _ = listen(&self.path).map(|listener| {
            let _ = self.kq.change(listener.as_raw_fd() as usize, sys::EVFILT_READ, sys::EV_ADD, 0);
            self.listener = listener;
        });
    }

    /// Keeps the computer awake while a turn runs; it may still sleep when
    /// its lid is closed on battery.
    fn awake(&mut self, on: bool) {
        if !on {
            if let Some(mut child) = self.awake.take() {
                let _ = sys::signal_group(child.id() as sys::Pid, sys::SIGKILL);
                let _ = child.kill();
                let _ = child.wait();
            }
            return;
        }
        if self.awake.is_some() {
            return;
        }
        use std::os::unix::process::CommandExt;
        let me = std::process::id().to_string();
        let mut command = if cfg!(target_os = "macos") {
            let mut c = std::process::Command::new("/usr/bin/caffeinate");
            c.args(["-i", "-w", &me]);
            c
        } else {
            let Some(inhibit) = ["/usr/bin/systemd-inhibit", "/bin/systemd-inhibit"].into_iter().find(|p| Path::new(p).exists()) else { return };
            let mut c = std::process::Command::new(inhibit);
            c.args(["--what=idle", "--who=Moonship", "--why=An agent is working", "--mode=block", "sleep", "infinity"]);
            c
        };
        command.stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).process_group(0);
        self.awake = command.spawn().ok();
    }

    /// Waits on the descriptors the driver has now.
    fn watch_driver(&mut self) {
        let fds = self.driver.fds();
        for &fd in self.watched.iter().filter(|fd| !fds.contains(fd)) {
            let _ = self.kq.change(fd as usize, sys::EVFILT_READ, sys::EV_DELETE, 0);
        }
        for &fd in fds.iter().filter(|fd| !self.watched.contains(fd)) {
            let _ = self.kq.change(fd as usize, sys::EVFILT_READ, sys::EV_ADD, 0);
        }
        self.watched = fds;
    }

    /// Takes in what the driver told, then tells everyone what changed.
    fn settle(&mut self) {
        for _ in 0..64 {
            let events = self.driver.events();
            if events.is_empty() {
                break;
            }
            for event in events {
                self.talk.apply(event, self.driver.as_mut());
            }
        }
        let working = self.talk.working();
        if working || self.driver.busy() {
            self.quiet_since = None;
            self.rested = false;
        } else if self.quiet_since.is_none() {
            self.quiet_since = Some(Instant::now());
        }
        self.awake(working);
        self.talk.publish_state();
        let lines = self.talk.take_out();
        if !lines.is_empty() {
            let mut bytes = Vec::with_capacity(lines.iter().map(|l| l.len() + 1).sum());
            for line in &lines {
                bytes.extend_from_slice(line.as_bytes());
                bytes.push(b'\n');
            }
            let fds: Vec<RawFd> = self.clients.iter().filter(|(_, c)| c.ready).map(|(&fd, _)| fd).collect();
            for fd in fds {
                if let Some(client) = self.clients.get_mut(&fd) {
                    client.outbox.extend_from_slice(&bytes);
                }
                self.flush(fd);
            }
        }
        self.show.items(self.talk.take_shown());
        let state = self.talk.state();
        let ask = state.arr("asks").first().and_then(|id| id.as_str()).and_then(|id| self.talk.item(id));
        let end = self.talk.last_end();
        self.show.status(&state, end.as_deref(), ask.as_ref());
    }

    fn accept(&mut self) {
        loop {
            let stream = match self.listener.accept() {
                Ok((stream, _)) => stream,
                Err(_) => return,
            };
            if stream.set_nonblocking(true).is_err() {
                continue;
            }
            let fd = stream.as_raw_fd();
            let inside = match (self.keeper, sys::peer_pid(fd)) {
                (Some(keeper), Some(pid)) => descends(pid as sys::Pid, keeper),
                // A peer that cannot be told is no person's window.
                (Some(_), None) => true,
                (None, _) => false,
            };
            if self.kq.change(fd as usize, sys::EVFILT_READ, sys::EV_ADD, 0).is_err() {
                continue;
            }
            let who = Who { inside, by: String::new() };
            self.clients.insert(fd, Client { stream, inbox: Vec::new(), outbox: Vec::new(), ready: false, who, writing: false });
        }
    }

    fn drop_client(&mut self, fd: RawFd) {
        if let Some(client) = self.clients.remove(&fd) {
            let _ = self.kq.change(fd as usize, sys::EVFILT_READ, sys::EV_DELETE, 0);
            drop(client);
        }
    }

    fn read(&mut self, fd: RawFd) {
        let mut buffer = [0u8; 64 << 10];
        // A client gone after its last line is still heard: a window that
        // sent and died at once sent.
        let mut ended = false;
        loop {
            let Some(client) = self.clients.get_mut(&fd) else { return };
            match client.stream.read(&mut buffer) {
                Ok(0) => {
                    ended = true;
                    break;
                }
                Ok(n) => client.inbox.extend_from_slice(&buffer[..n]),
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => break,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                Err(_) => return self.drop_client(fd),
            }
            if client.inbox.len() > LINE_MAX && !client.inbox[..LINE_MAX].contains(&b'\n') {
                return self.drop_client(fd);
            }
        }
        loop {
            let (line, ready, who) = {
                let Some(client) = self.clients.get_mut(&fd) else { return };
                let Some(end) = client.inbox.iter().position(|&b| b == b'\n') else {
                    if ended {
                        self.drop_client(fd);
                    }
                    return;
                };
                let mut line: Vec<u8> = client.inbox.drain(..=end).collect();
                line.pop();
                (line, client.ready, client.who.clone())
            };
            let Some(value) = std::str::from_utf8(&line).ok().and_then(|text| J::parse(text.trim_end_matches('\r'))) else {
                if !ready {
                    return self.drop_client(fd);
                }
                continue;
            };
            if ready {
                let answer = self.talk.request(&who, &value, self.driver.as_mut());
                // What the request changed goes first, then its answer.
                self.settle();
                if let Some(client) = self.clients.get_mut(&fd) {
                    client.outbox.extend_from_slice(answer.as_bytes());
                    client.outbox.push(b'\n');
                }
                self.flush(fd);
            } else {
                self.hello(fd, &value);
            }
        }
    }

    /// The first line a client sends, answered with its first part.
    fn hello(&mut self, fd: RawFd, hello: &J) {
        if hello.num("hello").is_none() {
            return self.drop_client(fd);
        }
        let since = hello.get("since").and_then(|s| Some((s.str("epoch")?.to_owned(), s.num("n")? as u64)));
        let last = hello.num("last").map_or(40, |l| l.max(0.0) as usize).min(LAST_MAX);
        let by: String = hello.str("by").or_else(|| hello.str("app")).unwrap_or_default().chars().filter(|c| !c.is_control()).take(80).collect();
        // Whatever is owed to the others goes before this client joins.
        self.settle();
        let lines = self.talk.hello(since.as_ref().map(|(e, n)| (e.as_str(), *n)), last);
        self.settle();
        let Some(client) = self.clients.get_mut(&fd) else { return };
        client.who.by = by;
        for line in lines {
            client.outbox.extend_from_slice(line.as_bytes());
            client.outbox.push(b'\n');
        }
        client.ready = true;
        self.flush(fd);
    }

    fn flush(&mut self, fd: RawFd) {
        let Some(client) = self.clients.get_mut(&fd) else { return };
        while !client.outbox.is_empty() {
            match client.stream.write(&client.outbox) {
                Ok(0) => return self.drop_client(fd),
                Ok(n) => {
                    client.outbox.drain(..n);
                }
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                    if client.outbox.len() > OWED_MAX {
                        return self.drop_client(fd);
                    }
                    if !client.writing {
                        client.writing = true;
                        let _ = self.kq.change(fd as usize, sys::EVFILT_WRITE, sys::EV_ADD | sys::EV_ONESHOT, 0);
                    }
                    return;
                }
                Err(_) => return self.drop_client(fd),
            }
        }
    }

    /// Sends a message as the Terminal's line does.
    pub fn say(&mut self, text: &str) {
        let key = super::journal::new_id().unwrap_or_default();
        let request = J::obj().with("key", key).with("do", "send").with("text", text).with("when", "now");
        let who = Who { inside: true, by: String::new() };
        let answer = self.talk.request(&who, &request, self.driver.as_mut());
        if let Some(error) = J::parse(&answer).and_then(|a| a.str("error").map(str::to_owned)) {
            self.show.items(vec![J::obj().with("id", "error").with("kind", "note").with("tone", "bad").with("text", error)]);
        }
        self.settle();
    }

    /// Keys typed in the Terminal: a line sends a message, as a program in
    /// a Terminal may.
    fn keys(&mut self) {
        let mut buffer = [0u8; 4096];
        match io::stdin().lock().read(&mut buffer) {
            Ok(0) | Err(_) => {
                self.show.hung_up();
                self.interactive = false;
                let _ = self.kq.change(0, sys::EVFILT_READ, sys::EV_DELETE, 0);
            }
            Ok(n) => {
                for text in self.show.keys(&buffer[..n]) {
                    self.say(&text);
                }
            }
        }
    }
}

impl Drop for Host {
    fn drop(&mut self) {
        self.awake(false);
        self.driver.end();
        let _ = std::fs::remove_file(&self.path);
    }
}
