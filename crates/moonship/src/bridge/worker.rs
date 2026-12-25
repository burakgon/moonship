//! A single detached process owns each live SSH connection. The SSH
//! process never inherits the Terminal, its input or a local Core socket.
//! The lock is authoritative even if the App or worker died abruptly.
use super::{mux, profile::Host};
use crate::{cli, runtime::Runtime, sys, update::Version};
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::os::fd::{AsFd, AsRawFd, OwnedFd};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::os::unix::net::{UnixDatagram, UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

const MAGIC: &[u8; 8] = b"MOONBR01";
const HELLO: usize = 8 + 16 + 4 + 8;
/// More than this is no greeting.
const GREETING: usize = 64 << 10;
const DIAL: Duration = Duration::from_secs(12);

fn private_file(path: &Path, data: &[u8]) -> io::Result<()> {
    let mut file = File::options().write(true).create_new(true).mode(0o600).open(path)?;
    file.write_all(data)?;
    file.sync_all()
}

pub(super) fn device() -> io::Result<[u8; 16]> {
    let settings = crate::settings::path().ok_or_else(|| io::Error::other("no configuration directory"))?;
    let dir = settings
        .parent()
        .ok_or_else(|| io::Error::other("no settings directory"))?;
    let file = dir.join("device-id");
    if !file.exists() {
        fs::DirBuilder::new().recursive(true).mode(0o700).create(dir)?;
        let mut id = [0; 16];
        sys::random(&mut id)?;
        let staged = dir.join(format!(".device-{}", std::process::id()));
        private_file(&staged, &id)?;
        let result = fs::hard_link(&staged, &file);
        let _ = fs::remove_file(staged);
        if let Err(e) = result
            && e.kind() != io::ErrorKind::AlreadyExists
        {
            return Err(e);
        }
    }
    fs::read(file)?
        .try_into()
        .map_err(|_| io::Error::other("invalid Moonship device identity"))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Keeper {
    pub pid: i32,
    pub started: u64,
}
impl Keeper {
    /// Whether it runs still: another process given its number is not it.
    pub fn lives(self) -> bool {
        sys::process(self.pid).is_some_and(|process| process.started == self.started)
    }

    /// The number its file names, of one that runs or was killed: one that
    /// is shut down takes the file away.
    pub fn named() -> io::Result<i32> {
        fs::read_to_string(Runtime::locate().keeper_pid_file())?.trim().parse::<i32>().map_err(io::Error::other)
    }

    pub fn current() -> io::Result<Self> {
        let pid = Self::named()?;
        let started = sys::process(pid)
            .ok_or_else(|| io::Error::other("Keeper is gone"))?
            .started;
        Ok(Self { pid, started })
    }

    // Check after connect, before the first byte. The socket is fixed
    // now and cannot move to a replacement with recycled Terminal IDs.
    pub fn check(self) -> io::Result<()> {
        if Self::current()? != self {
            return Err(io::Error::other("remote Keeper changed"));
        }
        Ok(())
    }
}

/// SSH or the authenticated Direct relay carries the Bridge over
/// standard input and output. This child never listens on TCP.
pub fn serve() -> io::Result<()> {
    let identity = device()?;
    // Waiting for a real reply also orders the welcome after publication
    // of the Keeper's pid file on a cold start.
    if !matches!(cli::ask(&crate::wire::Request::Layout)?, crate::wire::Reply::Sidebar(_)) {
        return Err(io::Error::other("remote Core did not become ready"));
    }
    // Over SSH, in the background of a Mac: one in the person's login does
    // the work, and this one carries what is said.
    if let Some((far, first)) = super::carry::begun() {
        return super::carry::carry(far, first);
    }
    let keeper = Keeper::current().inspect_err(|_| {
        // Distinct from a greeting, even for older readers. No session
        // or terminal number can be accepted on this failed connection.
        let mut failure = [0; HELLO];
        failure[..8].copy_from_slice(b"MOONKP01");
        failure[8] = u8::from(cfg!(target_os = "macos"));
        let _ = io::stdout().write_all(&failure);
    })?;
    let reader = File::from(io::stdin().as_fd().try_clone_to_owned()?);
    let mut writer = File::from(io::stdout().as_fd().try_clone_to_owned()?);
    let mut hello = Vec::with_capacity(HELLO);
    hello.extend_from_slice(MAGIC);
    hello.extend_from_slice(&identity);
    hello.extend_from_slice(&keeper.pid.to_le_bytes());
    hello.extend_from_slice(&keeper.started.to_le_bytes());
    let incoming = super::incoming::Incoming::new()?;
    writer.write_all(&hello)?;
    match mux::run(reader, writer, mux::Side::Host(keeper, &incoming.stop)) {
        Err(e) if matches!(e.kind(), io::ErrorKind::UnexpectedEof | io::ErrorKind::BrokenPipe) => Ok(()),
        result => result.map(drop),
    }
}

#[derive(Clone, Debug)]
pub struct Paths {
    base: PathBuf,
    pin: PathBuf,
}

fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write;
    let mut result = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        let _ = write!(result, "{byte:02x}");
    }
    result
}

#[derive(Debug)]
pub(super) enum Status {
    Offline(String),
    Connecting,
    Retrying(String),
    Online { epoch: String, delay: String },
}
impl Status {
    pub fn name(&self) -> &'static str {
        match self {
            Self::Offline(_) => "offline",
            Self::Connecting => "connecting",
            Self::Retrying(_) => "retrying",
            Self::Online { .. } => "online",
        }
    }
    pub fn detail(self) -> String {
        match self {
            Self::Offline(reason) | Self::Retrying(reason) => reason,
            Self::Connecting => String::new(),
            Self::Online { delay, .. } => delay,
        }
    }
}

impl Paths {
    pub fn for_host(h: &Host) -> io::Result<Self> {
        let runtime = Runtime::locate();
        runtime.ensure_private()?;
        let digest = hex(&sys::sha256(h.pin().map_err(io::Error::other)?.as_os_str().as_encoded_bytes())[..8]);
        let base = runtime.dir.join(format!("b{digest}"));
        Ok(Self {
            base,
            pin: h.pin().map_err(io::Error::other)?,
        })
    }
    fn file(&self, extension: &str) -> PathBuf {
        self.base.with_extension(extension)
    }
    fn lock(&self) -> io::Result<File> {
        File::options()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .mode(0o600)
            .open(self.file("lock"))
    }
    /// Takes the link's lock, and writes into it which Moonship holds the
    /// link from now on; none where another process has it.
    fn claim(&self) -> io::Result<Option<File>> {
        let mut lock = self.lock()?;
        if !sys::try_lock(&lock)? {
            return Ok(None);
        }
        // Where a full disk takes no word, the next App begins it anew.
        let _ = lock.set_len(0).and_then(|()| write!(lock, "{} {}", Version::current(), std::process::id()));
        Ok(Some(lock))
    }
    fn running(&self) -> io::Result<bool> {
        // Probing with an exclusive flock can race another probe or the
        // worker that is starting. Only the active worker owns this socket.
        match UnixDatagram::unbound()?.connect(self.file("stop")) {
            Ok(()) => Ok(true),
            Err(e) if matches!(e.kind(), io::ErrorKind::NotFound | io::ErrorKind::ConnectionRefused) => Ok(false),
            Err(e) => Err(e),
        }
    }
    /// Whether the link is one another login of this Mac left behind: it runs
    /// there, where its ssh has no account or will have none once it has to
    /// connect again; or it ended with that login, still wanted. One the
    /// person disconnected is neither.
    fn left_behind(&self) -> bool {
        let holder = || {
            let socket = UnixDatagram::unbound().ok()?;
            socket.connect(self.file("stop")).ok()?;
            sys::peer_pid(socket.as_raw_fd())
        };
        holder().is_some_and(|pid| crate::login::another(pid as sys::Pid)) || self.ended_with_its_login()
    }
    /// Which Moonship holds the link, as it wrote into the lock it holds:
    /// none where one of before 0.40 does, which wrote nothing.
    fn holder(&self) -> Option<Version> {
        let told = fs::read_to_string(self.file("lock")).ok()?;
        let (version, pid) = told.split_once(' ')?;
        sys::process(pid.parse().ok()?)?;
        Version::parse(version)
    }
    /// Whether the link is another Moonship's than this, as after an update:
    /// it lives on with what that one knew, and tells the other computer so.
    fn of_another_version(&self) -> bool {
        self.running().unwrap_or(false) && self.holder() != Some(Version::current())
    }
    fn ended_with_its_login(&self) -> bool {
        matches!(self.status(), Status::Offline(why) if why == LOGIN_ENDED)
    }
    fn publish(&self, s: &str) -> io::Result<()> {
        let tmp = self.file("tmp");
        fs::write(&tmp, s)?;
        fs::rename(tmp, self.file("status"))
    }
    fn state(&self) -> String {
        fs::read_to_string(self.file("status")).unwrap_or_default()
    }
    pub(super) fn status(&self) -> Status {
        let running = self.running().unwrap_or(false);
        let text = self.state();
        let (name, data) = text.split_once(' ').unwrap_or((&text, ""));
        match name {
            "offline" => Status::Offline(data.into()),
            _ if !running => Status::Offline(String::new()),
            "retrying" => Status::Retrying(data.into()),
            "online" => {
                let (epoch, delay) = data.split_once(' ').unwrap_or((data, ""));
                Status::Online {
                    epoch: epoch.into(),
                    delay: delay.into(),
                }
            }
            _ => Status::Connecting,
        }
    }
    pub fn forget(&self) -> io::Result<()> {
        self.stop()?;
        for path in [
            self.pin.clone(),
            self.file("status"),
            self.file("version"),
            self.file("log"),
            self.file("sock"),
            self.file("stop"),
        ] {
            if let Err(e) = fs::remove_file(path)
                && e.kind() != io::ErrorKind::NotFound
            {
                return Err(e);
            }
        }
        Ok(())
    }
    pub fn stop(&self) -> io::Result<()> {
        let until = Instant::now() + Duration::from_secs(4);
        let tx = UnixDatagram::unbound()?;
        tx.set_nonblocking(true)?;
        while self.running()? {
            let _ = tx.send_to(b"stop", self.file("stop"));
            if Instant::now() >= until {
                return Err(io::Error::other("bridge did not stop"));
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        // Stopped by the person, it is not begun anew.
        if self.ended_with_its_login() {
            self.publish("offline")?;
        }
        Ok(())
    }
    /// Which Moonship answered there last, as it said itself on the way.
    pub(super) fn version(&self) -> Option<Version> {
        Version::parse(fs::read_to_string(self.file("version")).ok()?.trim())
    }
    fn socket(&self, epoch: &str) -> PathBuf {
        self.file(&hex(&sys::sha256(epoch.as_bytes())[..6]))
    }
    fn check(&self, hello: &[u8; HELLO]) -> io::Result<String> {
        if &hello[..8] != MAGIC {
            return Err(io::Error::other("incompatible bridge, or login shell wrote to stdout"));
        }
        let identity = &hello[8..24];
        match private_file(&self.pin, identity) {
            Ok(()) => {}
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
                if fs::read(&self.pin)? != identity {
                    return Err(io::Error::new(
                        io::ErrorKind::PermissionDenied,
                        "Moonship device identity changed. Check the remote computer before pairing again",
                    ));
                }
            }
            Err(e) => return Err(e),
        }
        Ok(hex(&hello[8..]))
    }
}

pub struct Local<'a> {
    paths: &'a Paths,
    pub clients: UnixListener,
    pub stop: &'a UnixDatagram,
    epoch: String,
}
impl Local<'_> {
    pub fn measured(&self, latency: Duration) {
        let _ = self.paths.publish(&format!(
            "online {} {:.2} ms",
            self.epoch,
            latency.as_secs_f64() * 1000.
        ));
    }
}
impl Drop for Local<'_> {
    fn drop(&mut self) {
        let _ = fs::remove_file(self.paths.socket(&self.epoch));
    }
}

/// A link that broke, as whoever waits for it finds it while it is away.
#[derive(Default)]
pub struct Broken {
    offline: Option<Instant>,
}

impl Broken {
    /// Whether nothing comes of it any more. One that is begun anew, as after
    /// an update, says that it is offline for a moment before the new one
    /// says that it connects: only where that stands is it over. One to
    /// another start of that computer's Moonship is over at once.
    pub fn over(&mut self, state: &str, now: Instant) -> bool {
        const STANDS: Duration = Duration::from_secs(2);
        match state {
            "online" | "retrying" => self.offline = None,
            "offline" => return now.duration_since(*self.offline.get_or_insert(now)) >= STANDS,
            _ => return true,
        }
        false
    }
}

/// One App must never silently switch machines, or bind old Terminal
/// numbers to new programs after a reboot. The socket includes a digest
/// of the host device ID and the Keeper's process identity.
#[derive(Debug, Clone)]
pub struct Destination {
    pub name: String,
    paths: Paths,
    epoch: String,
}

impl Destination {
    /// Begins the link of a computer anew in this login of the Mac, where
    /// another login left it behind, and by this Moonship, where another
    /// began it. Nothing runs in one: what a person has there runs on that
    /// computer, and goes on.
    pub(super) fn renew(host: &Host) -> io::Result<()> {
        let paths = Paths::for_host(host)?;
        if paths.left_behind() {
            Self::connect(host)?;
        } else if paths.of_another_version() {
            // It does all of it itself: the App may be quit meanwhile.
            Self::supervisor(host, Some("over"))?.wait()?;
        }
        Ok(())
    }
    fn supervisor(host: &Host, how: Option<&str>) -> io::Result<Child> {
        let mut command = Command::new(crate::beside::own()?);
        command
            .args(["bridge", "supervise", &host.name])
            .args(how)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        cli::detached(&mut command)
    }
    // Listing a computer must never start or restart its transport.
    pub(super) fn online(host: &Host) -> io::Result<Option<Self>> {
        let paths = Paths::for_host(host)?;
        if let Status::Online { epoch, .. } = paths.status()
            && epoch.len() == 56 && paths.socket(&epoch).exists()
        {
            return Ok(Some(Self { name: host.name.clone(), paths, epoch }));
        }
        Ok(None)
    }
    /// Which device it is, and which Keeper runs there.
    pub fn epoch(&self) -> &str {
        &self.epoch
    }
    pub fn stream(&self) -> io::Result<UnixStream> {
        UnixStream::connect(self.paths.socket(&self.epoch))
    }
    pub fn state(&self) -> &'static str {
        match self.paths.status() {
            Status::Online { epoch, .. } if epoch == self.epoch => "online",
            Status::Online { .. } => "restarted",
            Status::Retrying(_) | Status::Connecting => "retrying",
            Status::Offline(_) => "offline",
        }
    }
    pub fn connect(host: &Host) -> io::Result<Self> {
        let paths = Paths::for_host(host)?;
        let again = paths.left_behind();
        if again {
            paths.stop()?;
        }
        let mut child = None;
        if !paths.running()? {
            child = Some(Self::supervisor(host, again.then_some("again"))?);
        }
        let started = Instant::now();
        loop {
            let state = paths.status();
            if let Status::Online { epoch, .. } = &state
                && epoch.len() == 56
                && paths.socket(epoch).exists()
            {
                if let Some(mut child) = child {
                    std::thread::spawn(move || {
                        let _ = child.wait();
                    });
                }
                return Ok(Self {
                    name: host.name.clone(),
                    paths,
                    epoch: epoch.clone(),
                });
            }
            if let Some(process) = &mut child
                && process.try_wait()?.is_some()
            {
                child = None;
            }
            if started.elapsed() > DIAL + Duration::from_secs(1)
                || (child.is_none()
                    && matches!(state, Status::Offline(_))
                    && started.elapsed() > Duration::from_millis(65))
            {
                return Err(io::Error::other(format!(
                    "{} unavailable. {} {}",
                    host.name,
                    state.name(),
                    state.detail()
                )));
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }
}

// Consume stderr concurrently so that an SSH diagnostic cannot block the
// transport. Keep the bounded tail in memory, including host key failures.
// The Moonship there says its version here before it serves.
fn diagnostic(mut pipe: impl Read, told: impl Fn(Version)) -> String {
    let mut buf = [0; 4096];
    let mut last = Vec::with_capacity(buf.len());
    let version = |line: &str| line.trim().strip_prefix("Moonship ").and_then(Version::parse);
    let mut asked = true;
    while let Ok(n @ 1..) = pipe.read(&mut buf) {
        let discard = (last.len() + n).saturating_sub(buf.len());
        last.drain(..discard);
        last.extend_from_slice(&buf[..n]);
        if asked && let Some(end) = last.iter().rposition(|&byte| byte == b'\n')
            && let Some(version) = String::from_utf8_lossy(&last[..end]).lines().find_map(version)
        {
            asked = false;
            told(version);
        }
    }
    String::from_utf8_lossy(&last)
        .lines()
        .rfind(|line| version(line).is_none())
        .unwrap_or_default()
        .chars()
        .filter(|c| !c.is_control())
        .take(220)
        .collect()
}

/// What the other side runs to serve a Bridge. The only user-controlled
/// token can be an absolute path with a strictly validated character set.
fn serving(host: &Host) -> String {
    // The far end is told which of a person's requests this end judges
    // (`super::GATES`); one before 0.30 knows no such word and ignores it.
    let gates = format!("{}={}", super::GATES_VAR, super::GATES);
    if let Some(bin) = &host.binary {
        return format!("exec /bin/sh -c '{bin} --version >&2; exec env {gates} {bin} bridge serve'");
    }
    // An empty one, left by a computer that was cut off from its power, is
    // none: it says nothing, and all is well with it.
    format!(
        r#"exec /bin/sh -c 'for p in /Applications/Moonship.app/Contents/MacOS/moonship "$HOME/.local/bin/moonship" /usr/local/bin/moonship /usr/bin/moonship; do if test -x "$p" && test -s "$p"; then "$p" --version >&2; exec env {gates} "$p" bridge serve; fi; done; if p=$(command -v moonship) && test -s "$p"; then exec env {gates} "$p" bridge serve; fi; echo "moonship: not found on $(uname -sm)" >&2; exit 127'"#
    )
}

/// SSH as every connection of ours uses it, with `command` there.
pub(super) fn ssh(host: &Host, command: &str) -> io::Result<Child> {
    let mut ssh = Command::new("ssh");
    ssh.args([
        "-T",
        "-oBatchMode=yes",
        "-oStrictHostKeyChecking=yes",
        "-oConnectTimeout=8",
        "-oConnectionAttempts=1",
        "-oControlPath=none",
        "-oControlMaster=no",
        "-oForwardAgent=no",
        "-oForwardX11=no",
        "-oClearAllForwardings=yes",
        "-oPermitLocalCommand=no",
        "-oServerAliveInterval=5",
        "-oServerAliveCountMax=2",
        "-oRemoteCommand=none",
    ]);
    if let Some(identity) = &host.identity {
        // OpenSSH otherwise warns and tries its defaults if -i is missing.
        if !Path::new(identity).is_file() {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "SSH identity file unavailable",
            ));
        }
        ssh.args(["-oIdentitiesOnly=yes", "-i", identity]);
    }
    if let Some(port) = host.port {
        ssh.arg("-p").arg(port.to_string());
    }
    if let Some(key) = &host.key {
        ssh.arg("-o").arg(format!("HostKeyAlias={key}"));
    }
    let addr = if let Some((user, addr)) = host.address.split_once('@') {
        ssh.args(["-l", user]);
        addr
    } else {
        &host.address
    };
    ssh.args(["--", addr, command]);
    ssh.stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
}

/// How many of these bytes come before the Bridge's own first ones, or
/// what may become them.
fn greeting(bytes: &[u8]) -> usize {
    (0..bytes.len()).find(|&at| bytes[at..].starts_with(MAGIC) || MAGIC.starts_with(&bytes[at..])).unwrap_or(bytes.len())
}

/// The ssh of a link, and what it says beside: ended with it.
struct Ssh {
    child: Child,
    said: std::sync::mpsc::Receiver<String>,
}

impl Ssh {
    fn dial(host: &Host, paths: &Paths) -> io::Result<Self> {
        let mut child = ssh(host, &serving(host))?;
        let stderr = child.stderr.take().unwrap();
        let (tx, said) = std::sync::mpsc::channel();
        let version = paths.file("version");
        std::thread::spawn(move || {
            let _ = tx.send(diagnostic(stderr, |told| {
                let _ = fs::write(&version, told.to_string());
            }));
        });
        Ok(Self { child, said })
    }

    fn end(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }

    /// Ends it. An error has ssh's own last words with it.
    fn over<T>(mut self, result: io::Result<T>) -> io::Result<T> {
        self.end();
        let hint = self.said.recv_timeout(Duration::from_millis(125)).unwrap_or_default();
        if hint.is_empty() {
            return result;
        }
        result.map_err(|error| {
            let kind = if [
                "Host key verification failed",
                "Permission denied",
                "REMOTE HOST IDENTIFICATION HAS CHANGED",
                "no matching host key type",
                "Too many authentication failures",
            ]
            .iter()
            .any(|s| hint.contains(s))
            {
                io::ErrorKind::PermissionDenied
            } else {
                error.kind()
            };
            io::Error::new(kind, format!("{error}. {hint}"))
        })
    }
}

impl Drop for Ssh {
    fn drop(&mut self) {
        self.end();
    }
}

/// A connection on which the other computer has answered.
struct Answered {
    ssh: Ssh,
    reader: File,
    writer: File,
    epoch: String,
}

/// Connects; none where the person stopped it meanwhile.
fn dial(host: &Host, paths: &Paths, stop: Option<&UnixDatagram>) -> io::Result<Option<Answered>> {
    let mut ssh = Ssh::dial(host, paths)?;
    let result = (|| {
        let mut reader = File::from(OwnedFd::from(ssh.child.stdout.take().unwrap()));
        let writer = File::from(OwnedFd::from(ssh.child.stdin.take().unwrap()));
        let events = sys::Kqueue::new()?;
        let stop = stop.map(AsRawFd::as_raw_fd);
        for fd in std::iter::once(reader.as_raw_fd()).chain(stop) {
            events.change(fd as usize, sys::EVFILT_READ, sys::EV_ADD, 0)?;
        }
        let mut hello = [0; HELLO];
        let (mut got, mut before) = (0, 0);
        let mut ready = [sys::Kevent {
            ident: 0,
            filter: 0,
            flags: 0,
            fflags: 0,
            data: 0,
            udata: 0,
        }; 4];
        let until = Instant::now() + DIAL;
        while got < HELLO {
            if Instant::now() >= until {
                return Err(io::Error::new(io::ErrorKind::TimedOut, "SSH handshake timed out"));
            }
            let n = events.wait(&mut ready, Some(until.saturating_duration_since(Instant::now())))?;
            if ready[..n].iter().any(|e| stop.is_some_and(|fd| e.ident == fd as usize)) {
                return Ok(None);
            }
            if n == 0 {
                continue;
            }
            let read = reader.read(&mut hello[got..])?;
            if read == 0 {
                return Err(io::Error::other("SSH ended before the remote Moonship answered"));
            }
            got += read;
            // An account's shell may greet before it runs anything: its
            // words are let go.
            let skip = greeting(&hello[..got]);
            hello.copy_within(skip..got, 0);
            (got, before) = (got - skip, before + skip);
            if before > GREETING {
                return Err(io::Error::other("incompatible bridge, or login shell wrote to stdout"));
            }
        }
        Ok(Some((reader, writer, paths.check(&hello)?)))
    })();
    match result {
        Ok(Some((reader, writer, epoch))) => Ok(Some(Answered { ssh, reader, writer, epoch })),
        Ok(None) => ssh.over(Ok(None)),
        Err(e) => ssh.over(Err(e)),
    }
}

/// Carries what goes over a connection for as long as it lasts: true where
/// the person stopped it.
fn carry(answered: Answered, paths: &Paths, stop: &UnixDatagram, ever: &mut bool) -> io::Result<bool> {
    let Answered { ssh, reader, writer, epoch } = answered;
    let result = (|| {
        let socket = paths.socket(&epoch);
        let _ = fs::remove_file(&socket);
        let clients = UnixListener::bind(socket)?;
        clients.set_nonblocking(true)?;
        let local = Local {
            clients,
            stop,
            paths,
            epoch,
        };
        paths.publish(&format!("online {}", local.epoch))?;
        *ever = true;
        mux::run(reader, writer, mux::Side::Client(&local))
    })();
    ssh.over(result)
}

/// Why a link ended whose login has: no account is known there any more, so
/// ssh would fail for ever. The next window begins it anew.
const LOGIN_ENDED: &str = "the login it was connected in has ended";

/// Keeps the link to `host` until it is stopped. One begun `again`, after
/// another login's, was there before: it goes on trying where the first try
/// fails, as right after a log-in no network may be there yet.
pub fn supervise(host: &Host, again: bool) -> io::Result<()> {
    let paths = Paths::for_host(host)?;
    let Some(lock) = paths.claim()? else { return Ok(()) };
    hold(host, &paths, lock, again, None)
}

/// Takes the place of a link that another Moonship began, as the one before
/// an update. That one goes on until the other computer has answered this
/// one: what goes over the link stops for a moment only, and nothing does
/// where this one gets no answer. One that has no connection just then has
/// nothing to lose, and gives way at once.
pub fn take_over(host: &Host) -> io::Result<()> {
    let paths = Paths::for_host(host)?;
    // Of two Apps that start at once, one does it.
    let turn = File::options().write(true).create(true).truncate(false).mode(0o600).open(paths.file("turn"))?;
    if !sys::try_lock(&turn)? {
        return Ok(());
    }
    // Somebody waits for one that is just connecting.
    let until = Instant::now() + DIAL + Duration::from_secs(1);
    while matches!(paths.status(), Status::Connecting) && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(50));
    }
    if !paths.of_another_version() {
        return Ok(());
    }
    let answered = if matches!(paths.status(), Status::Online { .. }) { dial(host, &paths, None)? } else { None };
    // The person may have disconnected it meanwhile.
    if !paths.of_another_version() {
        return Ok(());
    }
    paths.stop()?;
    let Some(lock) = paths.claim()? else { return Ok(()) };
    drop(turn);
    hold(host, &paths, lock, true, answered)
}

/// Goes on with the link whose `lock` this process has, over the connection
/// the other computer has `answered` on, if there is one.
fn hold(host: &Host, paths: &Paths, lock: File, again: bool, mut answered: Option<Answered>) -> io::Result<()> {
    let stop_path = paths.file("stop");
    let _ = fs::remove_file(&stop_path);
    paths.publish("connecting")?;
    let stop = UnixDatagram::bind(&stop_path)?;
    let mut ever = again;
    let mut delay = Duration::from_millis(100);
    loop {
        let start = Instant::now();
        let result = match answered.take().map_or_else(|| dial(host, paths, Some(&stop)), |answered| Ok(Some(answered))) {
            Ok(Some(answered)) => carry(answered, paths, &stop, &mut ever),
            Ok(None) => Ok(true),
            Err(e) => Err(e),
        };
        if !matches!(result, Ok(true)) && crate::login::ended() {
            paths.publish(&format!("offline {LOGIN_ENDED}"))?;
            return Err(io::Error::other(LOGIN_ENDED));
        }
        let reason = match result {
            Ok(true) => break,
            Err(e) if !ever || e.kind() == io::ErrorKind::PermissionDenied => {
                paths.publish(&format!("offline {e}"))?;
                return Err(e);
            }
            Err(e) => format!("retrying {e}"),
            Ok(false) => "retrying".into(),
        };
        if start.elapsed() > Duration::from_secs(10) {
            delay = Duration::from_millis(100);
        }
        paths.publish(&reason)?;
        let mut jitter = [0u8; 1];
        let _ = sys::random(&mut jitter);
        stop.set_read_timeout(Some(delay + delay * u32::from(jitter[0]) / 1024))?;
        if stop.recv(&mut [0; 8]).is_ok() {
            break;
        }
        delay = (delay * 2).min(Duration::from_secs(5));
    }
    paths.publish("offline")?;
    drop(lock);
    drop(stop);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The link before an update says that it is offline as the new one
    /// takes its place: a command that waits there lost its answer then.
    #[test]
    fn a_link_that_is_begun_anew_is_waited_for_and_one_that_stays_away_is_not() {
        let (begun, mut broken) = (Instant::now(), Broken::default());
        let mut at = |ms: u64, state: &str| broken.over(state, begun + Duration::from_millis(ms));
        assert!(!at(0, "online") && !at(50, "offline") && !at(550, "offline") && !at(900, "retrying") && !at(1_400, "online"));
        // Away again, it has its time anew.
        assert!(!at(9_000, "offline") && !at(10_900, "offline") && at(11_000, "offline"));
        assert!(at(12_000, "restarted"));
    }

    #[test]
    fn a_shell_may_greet_before_the_bridge_begins() {
        for (bytes, skip) in [
            (&b"MOONBR01\x01\x02"[..], 0),
            (b"Welcome aboard, ada\nMOONBR01\x01", 20),
            // What may become the first bytes is kept until more is there.
            (b"Last login: today\nMOON", 18),
            (b"MOOMOONBR01", 3),
            (b"M", 0),
            (b"nothing of it", 13),
            (b"", 0),
        ] {
            assert_eq!(greeting(bytes), skip, "{:?}", String::from_utf8_lossy(bytes));
        }
    }
}
