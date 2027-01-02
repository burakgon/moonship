//! A single detached process owns each live SSH connection. The SSH
//! process never inherits the Terminal, its input or a local Core socket.
//! The lock is authoritative even if the App or worker died abruptly.
//! A link that a person wants goes on for as long as they do: its process
//! tries again whatever failed, and one that is gone is begun anew by any
//! window (`super::tended`).
use super::{by_road, known, mux, pace::{Pace, Why}, profile::Host};
use crate::road::way::Way;
use crate::store::{New, Reason, Store};
use crate::sys::Waits as _;
use crate::{cli, network::{me, revision}, road, runtime::Runtime, sys, update::Version, wire::{Reply, Request}};
use std::ffi::OsString;
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::os::fd::{AsFd, AsRawFd, OwnedFd};
use std::os::unix::ffi::OsStringExt;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::net::Shutdown;
use std::os::unix::net::{UnixDatagram, UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Condvar, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::{Duration, Instant};

pub(super) const MAGIC: &[u8; 8] = b"MOONBR01";
pub(crate) const HELLO: usize = 8 + 16 + 4 + 8;
/// More than this is no greeting.
pub(super) const GREETING: usize = 64 << 10;
pub(super) const DIAL: Duration = Duration::from_secs(12);
/// How much of that the road has at most, before SSH is tried.
const ROAD: Duration = Duration::from_secs(4);
/// How long a link waits for what this computer says of itself on the road:
/// the program that knows it may have to begin.
const KNOWS: Duration = Duration::from_secs(2);
/// How long the other computer has to say how it is found on the road, once a
/// link over SSH stands.
const SETTLES: Duration = Duration::from_secs(10);

/// How often a link in use looks whether the Moonship at its other end gave
/// way to a newer one; and for tests, in milliseconds.
const LOOKS: Duration = Duration::from_secs(10);
const LOOKS_MS: &str = "MOONSHIP_LINK_LOOKS_MS";
/// How seldom it tries where no other comes about.
const AT_MOST: Duration = Duration::from_secs(60 * 60);
/// How long the other end may take to say which it is.
const SAYS: Duration = Duration::from_secs(5);

/// How every reason begins that is this computer's own and not the other's.
pub const KEPT: &str = "What is kept here of this computer";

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
        // The computers it has links to know it by this from then on.
        let _ = crate::restore::flush_folder(&file);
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

    /// Whether none runs here, whoever it was: one that was killed is named
    /// still, and one that was shut down leaves nothing that leads to it. One
    /// that a full disk left without a name has its socket.
    pub fn gone() -> bool {
        match Self::named() {
            Ok(pid) => !crate::who::is_keeper(pid),
            Err(_) => !Runtime::locate().socket().exists(),
        }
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

/// The greeting that whoever connects knows from before, where it said so.
fn proof() -> Option<[u8; HELLO]> {
    let told = std::env::var(super::PROOF_VAR).ok()?;
    let mut proof = [0; HELLO];
    for (at, byte) in proof.iter_mut().enumerate() {
        *byte = u8::from_str_radix(told.get(2 * at..2 * at + 2)?, 16).ok()?;
    }
    Some(proof)
}

/// What is said to one that knows `proof`, before the greeting `own`: that
/// this is the same Moonship as then, the same computer with another Keeper,
/// or another computer. None where nothing is served then.
fn proven(proof: &[u8; HELLO], own: &[u8; HELLO]) -> (u8, bool) {
    const SAME: u8 = 1;
    const RESTARTED: u8 = 2;
    const ANOTHER: u8 = 3;
    match own {
        // It says itself that there is no Keeper to serve.
        _ if own.starts_with(b"MOONKP01") => (SAME, true),
        _ if own == proof => (SAME, true),
        _ if own[..24] == proof[..24] => (RESTARTED, false),
        _ => (ANOTHER, false),
    }
}

/// SSH, `moonship-link` or the authenticated Direct relay carries the Bridge
/// over standard input and output. This child never listens on TCP.
pub fn serve() -> io::Result<()> {
    road::introduced();
    let identity = device()?;
    // Waiting for a real reply also orders the welcome after publication
    // of the Keeper's pid file on a cold start.
    if !matches!(cli::ask(&Request::Layout)?, Reply::Sidebar(_)) {
        return Err(io::Error::other("remote Core did not become ready"));
    }
    // Over SSH, in the background of a Mac: one in the person's login does
    // the work, and this one carries what is said.
    if let Some(mut far) = super::carry::begun() {
        let mut first = super::carry::FIRST.to_vec();
        if let Some(proof) = proof() {
            let mut own = [0; HELLO];
            own[..first.len()].copy_from_slice(&first);
            far.read_exact(&mut own[first.len()..])?;
            let (says, serves) = proven(&proof, &own);
            if !serves {
                return io::stdout().write_all(&[says]);
            }
            first = [&[says][..], &own].concat();
        }
        return super::carry::carry(far, &first, super::carry::PATIENCE);
    }
    let keeper = Keeper::current().inspect_err(|_| {
        // Distinct from a greeting, even for older readers. No session
        // or terminal number can be accepted on this failed connection.
        let mut failure = [0; HELLO];
        failure[..8].copy_from_slice(b"MOONKP01");
        failure[8] = u8::from(cfg!(target_os = "macos"));
        let says = proof().map(|proof| proven(&proof, &failure).0);
        let _ = io::stdout().write_all(&says.into_iter().chain(failure).collect::<Vec<_>>());
    })?;
    let reader = File::from(io::stdin().as_fd().try_clone_to_owned()?);
    let mut writer = File::from(io::stdout().as_fd().try_clone_to_owned()?);
    let mut hello = [0; HELLO];
    hello[..8].copy_from_slice(MAGIC);
    hello[8..24].copy_from_slice(&identity);
    hello[24..28].copy_from_slice(&keeper.pid.to_le_bytes());
    hello[28..].copy_from_slice(&keeper.started.to_le_bytes());
    if let Some(proof) = proof() {
        let (says, serves) = proven(&proof, &hello);
        writer.write_all(&[says])?;
        if !serves {
            return Ok(());
        }
    }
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
    host: Host,
    pin: PathBuf,
}

/// What another process of Moonship's says to the one that holds a link.
const STOP: &[u8] = b"stop";
/// A person asks for it: it is tried now, whenever it would be. One that is up
/// looks now whether a newer Moonship is there.
const NOW: &[u8] = b"now";

/// Whether such a word asks it to stop: any but the other, as an earlier
/// Moonship knew none. Where one link takes another's place both listen, and
/// one of them can find that the other has the word. That to stop is said until
/// nobody holds the link any more (`Paths::stop`), so each hears it.
fn stops(link: &UnixDatagram) -> bool {
    let mut word = [0; 8];
    match link.recv(&mut word) {
        Ok(n) => word[..n] != *NOW,
        Err(e) => e.kind() != io::ErrorKind::WouldBlock,
    }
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
            host: h.clone(),
            pin: h.pin().map_err(io::Error::other)?,
        })
    }
    /// Whether the person wants this computer connected: from Connect until
    /// Disconnect. An earlier Moonship kept no word of it. There it is one
    /// that was connected once, unless what is left of its link says that the
    /// person ended it. None where the word does not read: they may have ended
    /// it, so nothing is begun before it does.
    pub fn wants(&self) -> Option<bool> {
        Some(self.host.wanted().ok()?.unwrap_or_else(|| self.pin.exists() && self.state().trim() != "offline"))
    }
    pub fn wanted(&self) -> bool {
        self.wants() == Some(true)
    }
    /// Whether one that failed for this is tried again: `ever` where it was
    /// there before, or is begun again.
    fn goes_on(&self, why: Why, ever: bool) -> bool {
        why != Why::Another && (ever || self.wanted())
    }
    /// Keeps what an earlier Moonship left to be read from the link: that
    /// goes as the next one begins, and as the computer starts again.
    pub(super) fn settle(&self) {
        let left = fs::read_to_string(self.file("status"));
        if self.host.wanted() == Ok(None) && self.pin.exists() && left.as_ref().err().is_none_or(|why| why.kind() == io::ErrorKind::NotFound) {
            let _ = self.host.want(left.unwrap_or_default().trim() != "offline");
        }
    }
    /// Why nobody holds the link though it is wanted: none where somebody
    /// does, or nobody wants it.
    pub(super) fn dropped(&self) -> Option<Why> {
        match self.status() {
            Status::Offline(reason) if self.wanted() && !self.running().unwrap_or(true) => Some(Why::read(&reason)),
            _ => None,
        }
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
        let (tmp, before) = (self.file("tmp"), self.state());
        fs::write(&tmp, s)?;
        fs::rename(tmp, self.file("status"))?;
        if known::differs(&before, s) {
            // Phones reach it by this link. As that ends, so may this process.
            if s.starts_with("offline") { revision::rises() } else { revision::rises_beside() }
        }
        Ok(())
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
            self.file("agent"),
            self.file("road"),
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
            let _ = tx.send_to(STOP, self.file("stop"));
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
    /// Ends the link over the way it goes by now. The next one, which begins
    /// by itself where it is wanted, goes by the way that is saved, and what
    /// was wrong with the one before is no more to be told of it.
    pub(super) fn leave_way(&self) -> io::Result<()> {
        self.stop()?;
        if self.file("status").exists() { self.publish("offline") } else { Ok(()) }
    }
    /// Has the next try made now. One that another version holds knows no
    /// such word, and would stop.
    pub fn hurry(&self) {
        if self.holder() == Some(Version::current()) {
            let _ = UnixDatagram::unbound().and_then(|tx| tx.set_nonblocking(true).and_then(|()| tx.send_to(NOW, self.file("stop"))));
        }
    }
    /// Has a link that is up go over to the Moonship that was put there just
    /// now: whether it did. Not where that computer goes on with the one before,
    /// as one that did not give way.
    pub(super) fn goes_over(&self) -> bool {
        let new = |version: Option<Version>| version.is_some_and(|version| version >= Version::current());
        let Status::Online { epoch, .. } = self.status() else { return false };
        if self.holder() != Some(Version::current()) || !new(serves(&self.socket(&epoch))) {
            return false;
        }
        self.hurry();
        let until = Instant::now() + DIAL;
        while !new(self.version()) {
            if Instant::now() >= until || !matches!(self.status(), Status::Online { .. }) {
                return false;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        true
    }
    /// By which way the link goes now is written down for whoever goes there
    /// beside it (`through`).
    fn goes_by(&self, road: bool) {
        let file = self.file("road");
        let _ = if road { fs::write(file, "") } else { fs::remove_file(file) };
    }
    /// Whether what goes there tries the road first: not where the link had to
    /// go over SSH.
    pub(super) fn goes_by_road(&self) -> bool {
        self.file("road").exists() || !matches!(self.status(), Status::Online { .. })
    }
    /// When its state was last written down.
    fn told_at(&self) -> Option<std::time::SystemTime> {
        fs::metadata(self.file("status")).ok()?.modified().ok()
    }
    /// Where the keys are asked for by which this link signs in: the agent of
    /// the login it was begun in. What a phone begins over SSH has none.
    pub(super) fn agent(&self) -> Option<PathBuf> {
        fs::read(self.file("agent")).ok().map(|told| PathBuf::from(OsString::from_vec(told))).filter(|agent| agent.exists())
    }
    /// Which Moonship answered there last, as it said itself on the way.
    pub(super) fn version(&self) -> Option<Version> {
        Version::parse(fs::read_to_string(self.file("version")).ok()?.trim())
    }
    /// The socket that leads over the link. Where this one takes the place of
    /// another there is one at every moment.
    fn listen(&self, epoch: &str) -> io::Result<UnixListener> {
        let socket = self.socket(epoch);
        if fs::symlink_metadata(&socket).is_err() {
            return UnixListener::bind(socket);
        }
        let staged = self.file("new");
        let _ = fs::remove_file(&staged);
        let clients = UnixListener::bind(&staged)?;
        fs::rename(staged, socket)?;
        Ok(clients)
    }
    fn socket(&self, epoch: &str) -> PathBuf {
        self.file(&hex(&sys::sha256(epoch.as_bytes())[..6]))
    }
    fn check(&self, hello: &[u8; HELLO]) -> io::Result<String> {
        if &hello[..8] != MAGIC {
            return Err(io::Error::other("incompatible bridge, or login shell wrote to stdout"));
        }
        let identity = &hello[8..24];
        const CHANGED: &str = "Moonship device identity changed. Check the remote computer before pairing again";
        let kept = |why: crate::store::Trouble| io::Error::other(format!("{KEPT} cannot be read: {}", why.reason()));
        let pin = Store::new(&self.pin);
        if pin.read().map_err(kept)?.as_deref() != Some(identity) {
            let pinned = pin.change_as(|held| held == identity, |held| match held {
                // One that is cut short was left by a first try on a full disk,
                // which connected nothing: an earlier Moonship wrote it at its
                // place. What is there of it has to be this computer's.
                None => Ok((New::Bytes(identity.to_vec()), ())),
                Some(held) if held.len() < identity.len() && identity.starts_with(held) => Ok((New::Bytes(identity.to_vec()), ())),
                Some(held) if held == identity => Ok((New::Same, ())),
                Some(_) => Err(Reason::from(CHANGED)),
            });
            pinned.map_err(|Reason(why)| match why == CHANGED {
                true => io::Error::new(io::ErrorKind::PermissionDenied, why),
                false => io::Error::other(format!("{KEPT} could not be written: {why}")),
            })?;
        }
        Ok(hex(&hello[8..]))
    }
}

/// The way from a link to the one that takes its place, for what is open.
pub struct Next {
    to: mpsc::Sender<mux::Passed>,
    bell: UnixStream,
}

/// Its other end. What nobody takes any more ends with it.
pub struct Before {
    pub from: mpsc::Receiver<mux::Passed>,
    pub bell: UnixStream,
}

impl Next {
    pub fn begin() -> io::Result<(Self, Before)> {
        let ((to, from), (bell, theirs)) = (mpsc::channel(), UnixStream::pair()?);
        bell.set_nonblocking(true)?;
        theirs.set_nonblocking(true)?;
        Ok((Self { to, bell }, Before { from, bell: theirs }))
    }
    pub fn takes(&self, passed: mux::Passed) {
        if self.to.send(passed).is_ok() {
            let _ = (&self.bell).write(&[0]);
        }
    }
}

/// What a link and the one that takes its place know of each other.
pub struct Turn {
    looks: Duration,
    /// The next one, once there is one: it has the socket, and what begins
    /// from then on goes over it.
    next: Mutex<Option<Next>>,
    /// The next one ended too: this one goes with it.
    over: AtomicBool,
    /// Rung with each of these two: this one hears of it at once, whatever it
    /// waits for, and lets go of what is the next one's.
    rings: UnixStream,
    hears: UnixStream,
    /// Something is open over the link.
    used: AtomicBool,
    /// It is to look now, whether or not something is.
    now: AtomicBool,
    /// This one ended, and whether it was told to.
    ended: Mutex<Option<bool>>,
    bell: Condvar,
}

impl Turn {
    fn new() -> io::Result<Self> {
        let looks = std::env::var(LOOKS_MS).ok().and_then(|ms| ms.parse().ok()).map_or(LOOKS, Duration::from_millis);
        let (rings, hears) = UnixStream::pair()?;
        rings.set_nonblocking(true)?;
        hears.set_nonblocking(true)?;
        Ok(Self { looks, next: None.into(), over: false.into(), rings, hears, used: false.into(), now: false.into(), ended: None.into(), bell: Condvar::new() })
    }
    /// What rings once there is a next one, and once that ended.
    pub fn bell(&self) -> &UnixStream {
        &self.hears
    }
    fn ring(&self) {
        let _ = (&self.rings).write(&[0]);
    }
    /// Waits for as long, until the link ended or until it is to look now:
    /// whether it was told to end, where it did.
    fn wait(&self, long: Duration) -> Option<bool> {
        let ended = self.ended.lock().unwrap_or_else(PoisonError::into_inner);
        *self.bell.wait_timeout_while(ended, long, |ended| ended.is_none() && !self.now.load(Ordering::Acquire)).unwrap_or_else(PoisonError::into_inner).0
    }
    fn look(&self) {
        let _waits = self.ended.lock().unwrap_or_else(PoisonError::into_inner);
        self.now.store(true, Ordering::Release);
        self.bell.notify_all();
    }
    fn end(&self, told: bool) {
        *self.ended.lock().unwrap_or_else(PoisonError::into_inner) = Some(told);
        self.bell.notify_all();
    }
    pub fn next(&self) -> MutexGuard<'_, Option<Next>> {
        self.next.lock().unwrap_or_else(PoisonError::into_inner)
    }
    pub fn over(&self) -> bool {
        self.over.load(Ordering::Acquire)
    }
    pub fn uses(&self, open: bool) {
        self.used.store(open, Ordering::Release);
    }
}

pub struct Local<'a> {
    paths: &'a Paths,
    pub clients: UnixListener,
    pub stop: &'a UnixDatagram,
    pub turn: &'a Turn,
    /// The link whose place this one took.
    pub before: Option<Before>,
    epoch: String,
}
impl Local<'_> {
    /// One end of a link, for a test of what comes over it.
    #[cfg(test)]
    pub fn tried(base: PathBuf, before: Option<Before>, test: impl FnOnce(&Local)) {
        let host = Host { name: "studio".into(), address: "studio.test".into(), port: None, key: None, binary: None, identity: None };
        let paths = Paths { pin: base.with_extension("pin"), base, host };
        let stop = UnixDatagram::unbound().unwrap();
        let (turn, clients) = (Turn::new().unwrap(), paths.listen("epoch").unwrap());
        clients.set_nonblocking(true).unwrap();
        test(&Local { paths: &paths, clients, stop: &stop, turn: &turn, before, epoch: "epoch".into() });
    }
    pub fn measured(&self, latency: Duration) {
        // From then on the next one says how it is.
        let next = self.turn.next();
        if next.is_none() {
            let _ = self.paths.publish(&format!(
                "online {} {:.2} ms",
                self.epoch,
                latency.as_secs_f64() * 1000.
            ));
        }
    }
    /// Whether what came for the link asks it to stop. Asked to try now, it
    /// looks whether a newer Moonship is there.
    pub fn stops(&self) -> bool {
        let stops = stops(self.stop);
        if !stops {
            self.turn.look();
        }
        stops
    }
}
impl Drop for Local<'_> {
    fn drop(&mut self) {
        // The next one has its own socket there.
        let next = self.turn.next();
        if next.is_none() {
            let _ = fs::remove_file(self.paths.socket(&self.epoch));
        }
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
    /// Begins the link of a computer as a window starts, where the person
    /// wants it and nobody holds it; anew in this login of the Mac, where
    /// another login left it behind; and by this Moonship, where another
    /// began it. Nothing runs in one: what a person has there runs on that
    /// computer, and goes on.
    pub(super) fn renew(host: &Host) -> io::Result<()> {
        let paths = Paths::for_host(host)?;
        paths.settle();
        if paths.left_behind() {
            Self::connect(host)?;
        } else if paths.of_another_version() {
            // It runs, so somebody connected it, whichever Moonship heard so.
            let _ = host.want(true);
            // It does all of it itself: the App may be quit meanwhile.
            if let Some(mut child) = Self::supervisor(host, Some("over"))? {
                child.wait()?;
            }
        } else if paths.dropped().is_some_and(|why| why != Why::Another) {
            Self::begin(host)?;
        }
        Ok(())
    }
    /// Begins a link that nobody holds, for nobody who waits for it. Of two
    /// that are begun at once, as by two windows, one goes on.
    pub(super) fn begin(host: &Host) -> io::Result<()> {
        let Some(mut child) = Self::supervisor(host, Some("wanted"))? else { return Ok(()) };
        std::thread::Builder::new().name("link".into()).spawn(move || drop(child.wait())).map(drop)
    }
    /// The process that is to hold a link: apart from this one, whose child it
    /// is where that cannot be.
    fn supervisor(host: &Host, how: Option<&str>) -> io::Result<Option<Child>> {
        let exe = crate::beside::own()?;
        let words: Vec<&str> = ["bridge", "supervise", &host.name].into_iter().chain(how).collect();
        if crate::apart::begin_here(exe, &words) {
            return Ok(None);
        }
        let mut command = Command::new(exe);
        command.args(words).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        cli::detached(&mut command).map(Some)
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
    /// Which Moonship answered there last.
    pub fn version(&self) -> Option<Version> {
        self.paths.version()
    }
    pub fn stream(&self) -> io::Result<UnixStream> {
        UnixStream::connect(self.paths.socket(&self.epoch))
    }
    /// Another computer, which nobody has reached.
    #[cfg(test)]
    pub fn other(name: &str) -> Self {
        let host = Host { name: name.into(), address: name.into(), port: None, key: None, binary: None, identity: None };
        Self { name: name.into(), paths: Paths { base: "/nowhere".into(), host, pin: "/nowhere".into() }, epoch: String::new() }
    }
    pub fn state(&self) -> &'static str {
        match self.paths.status() {
            Status::Online { epoch, .. } if epoch == self.epoch => "online",
            Status::Online { .. } => "restarted",
            Status::Retrying(_) | Status::Connecting => "retrying",
            Status::Offline(_) => "offline",
        }
    }
    /// For a command: one that is on its way back is waited for.
    pub fn connect(host: &Host) -> io::Result<Self> {
        Self::reach(host, false)
    }
    /// For a person who asks for the computer: one that waits for its next
    /// try is tried now, and where that fails they hear why at once.
    pub fn press(host: &Host) -> io::Result<Self> {
        Self::reach(host, true)
    }
    fn reach(host: &Host, pressed: bool) -> io::Result<Self> {
        let paths = Paths::for_host(host)?;
        let again = paths.left_behind();
        if again {
            paths.stop()?;
        }
        let (mut child, mut begun, told) = (None, false, paths.told_at());
        if !paths.running()? {
            child = Self::supervisor(host, again.then_some("again"))?;
            begun = true;
        } else if pressed {
            paths.hurry();
        }
        // One that is nobody's child says by its first word that it came.
        let mut apart = begun && child.is_none();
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
                && let Some(ended) = process.try_wait()?
            {
                child = None;
                // Where another was faster, as the one of a window that looked
                // just then, this one left the link to it without a word: then
                // the first word of that one is waited for.
                apart = ended.success();
            }
            // One that is wanted tries again by itself from here on.
            let failed = matches!(state, Status::Retrying(_)) && (begun || pressed && paths.told_at() != told);
            if failed
                || started.elapsed() > DIAL + Duration::from_secs(1)
                || (child.is_none()
                    && (!apart || paths.told_at() != told && paths.state() != "connecting")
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

/// What ssh says, over its last line, of a computer that shows another host
/// key than the one known of it.
const CHANGED: &str = "REMOTE HOST IDENTIFICATION HAS CHANGED";

/// The version of the Moonship there, on a line of its own.
fn version(line: &str) -> Option<Version> {
    line.trim().strip_prefix("Moonship ").and_then(Version::parse)
}

// Consume stderr concurrently so that an SSH diagnostic cannot block the
// transport. Keep the bounded tail in memory, including host key failures.
// The Moonship there says its version here before it serves, the shell that
// begins it what its computer is, and the far end how that is found from now
// on: each of these is `told` once.
fn diagnostic(mut pipe: impl Read, told: impl Fn(&str)) -> String {
    const KINDS: usize = 3;
    let mut buf = [0; 4096];
    let mut last = Vec::with_capacity(buf.len());
    let own = |line: &str| {
        let way = road::told_way(line).is_some();
        [version(line).is_some(), me::is(line) && !way, way]
    };
    let mut heard = [false; KINDS];
    while let Ok(n @ 1..) = pipe.read(&mut buf) {
        let discard = (last.len() + n).saturating_sub(buf.len());
        last.drain(..discard);
        last.extend_from_slice(&buf[..n]);
        if heard != [true; KINDS] && let Some(end) = last.iter().rposition(|&byte| byte == b'\n') {
            for line in String::from_utf8_lossy(&last[..end]).lines() {
                for (heard, own) in heard.iter_mut().zip(own(line)) {
                    if own && !std::mem::replace(heard, true) {
                        told(line);
                    }
                }
            }
        }
    }
    let last = String::from_utf8_lossy(&last);
    // Its last line is the same for a key that changed as for one that is
    // not known yet, which a person takes for the harmless one.
    let changed = if last.contains(CHANGED) { format!("{CHANGED}. ") } else { String::new() };
    let said = last.lines().rfind(|line| own(line) == [false; KINDS]).unwrap_or_default();
    changed.chars().chain(said.chars().filter(|c| !c.is_control()).take(220)).collect()
}

/// What the other side runs to serve a Bridge. The only user-controlled
/// token can be an absolute path with a strictly validated character set.
/// `asks` has its shell say beside what that computer is. `who` is what this
/// one says of itself, so that it may come in over the road from then on
/// (`road::says_who`).
pub(super) fn serving(host: &Host, asks: bool, who: Option<&str>) -> String {
    // On its own, so that nothing waits for it, and nobody has to collect it.
    let asks = if asks { format!("( ( {} ) >/dev/null & ); ", me::ASKS) } else { String::new() };
    // The far end is told which of a person's requests this end judges
    // (`super::GATES`); one before 0.30 knows no such word and ignores it.
    let gates = format!("{}={}{}{}", super::GATES_VAR, super::GATES, if who.is_some() { " " } else { "" }, who.unwrap_or_default());
    if let Some(bin) = &host.binary {
        return format!("exec /bin/sh -c '{asks}{bin} --version >&2; exec env {gates} {bin} bridge serve'");
    }
    // An empty one, left by a computer that was cut off from its power, is
    // none: it says nothing, and all is well with it.
    format!(
        r#"exec /bin/sh -c '{asks}for p in /Applications/Moonship.app/Contents/MacOS/moonship "$HOME/.local/bin/moonship" /usr/local/bin/moonship /usr/bin/moonship; do if test -x "$p" && test -s "$p"; then "$p" --version >&2; exec env {gates} "$p" bridge serve; fi; done; if p=$(command -v moonship) && test -s "$p"; then exec env {gates} "$p" bridge serve; fi; echo "moonship: not found on $(uname -sm)" >&2; exit 127'"#
    )
}

/// The simulators and emulators of that computer, for a phone that sees them
/// through this one.
pub(super) fn devices(host: &Host) -> String {
    if let Some(bin) = &host.binary {
        return format!("exec /bin/sh -c 'exec {bin} bridge devices'");
    }
    r#"exec /bin/sh -c 'for p in /Applications/Moonship.app/Contents/MacOS/moonship "$HOME/.local/bin/moonship" /usr/local/bin/moonship /usr/bin/moonship; do if test -x "$p" && test -s "$p"; then exec "$p" bridge devices; fi; done; exec moonship bridge devices'"#.into()
}

/// SSH as every connection of ours uses it, with `command` there.
pub(super) fn ssh(host: &Host, command: &str) -> io::Result<Child> {
    ssh_with(host, &[], Some(command))?.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn()
}

/// The same with `options` of its own, and where it needs none no command.
pub(super) fn ssh_with(host: &Host, options: &[&str], command: Option<&str>) -> io::Result<Command> {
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
    ssh.args(options).args(["--", addr]).args(command);
    Ok(ssh)
}

/// How many of these bytes come before the Bridge's own first ones, or
/// what may become them.
pub(super) fn greeting(bytes: &[u8]) -> usize {
    (0..bytes.len()).find(|&at| bytes[at..].starts_with(MAGIC) || MAGIC.starts_with(&bytes[at..])).unwrap_or(bytes.len())
}

/// The ssh of a link, and what it says beside: ended with it.
struct Ssh {
    child: Child,
    said: mpsc::Receiver<String>,
    /// The Moonship there, which says so before it answers.
    version: Arc<OnceLock<Version>>,
    /// That computer has said how it is found on the road, and is there now.
    way: Arc<AtomicBool>,
}

impl Ssh {
    /// Which Moonship is there, is written into `file` as soon as it says so,
    /// also where it never answers.
    fn dial(host: &Host, file: Option<PathBuf>) -> io::Result<Self> {
        let mut child = ssh(host, &serving(host, true, road::says_who(KNOWS).as_deref()))?;
        let stderr = child.stderr.take().unwrap();
        let (tx, said) = mpsc::channel();
        let (serves, way) = (Arc::new(OnceLock::new()), Arc::new(AtomicBool::new(false)));
        let (heard, there, saved) = (serves.clone(), way.clone(), host.clone());
        std::thread::spawn(move || {
            let _ = tx.send(diagnostic(stderr, |line| match (version(line), road::told_way(line)) {
                (Some(version), _) => {
                    let _ = heard.set(version);
                    if let Some(file) = &file {
                        let _ = fs::write(file, version.to_string());
                    }
                }
                // Where it cannot be kept the link stays as it is, over SSH.
                (None, Some(way)) => there.store(saved.keep_way(&way).is_ok(), Ordering::Release),
                (None, None) => known::says(&saved.name, line),
            }));
        });
        Ok(Self { child, said, version: serves, way })
    }

    /// Which Moonship is there: none where it does not say so.
    fn version(&self) -> Option<Version> {
        let until = Instant::now() + SAYS;
        while self.version.get().is_none() && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(5));
        }
        self.version.get().copied()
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
                CHANGED,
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

/// What carries a link: ended with it.
enum Carrier {
    Ssh(Ssh),
    /// A stream of the road (`by_road`). `moonship-link` has the connection.
    Road { stream: UnixStream, version: Arc<OnceLock<Version>> },
}

impl Carrier {
    /// Which Moonship is there, once it has said so.
    fn told(&self) -> Arc<OnceLock<Version>> {
        match self {
            Self::Ssh(ssh) => ssh.version.clone(),
            Self::Road { version, .. } => version.clone(),
        }
    }
    /// The same, waited for.
    fn version(&self) -> Option<Version> {
        match self {
            Self::Ssh(ssh) => ssh.version(),
            Self::Road { version, .. } => version.get().copied(),
        }
    }
    fn over<T>(self, result: io::Result<T>) -> io::Result<T> {
        match self {
            Self::Ssh(ssh) => ssh.over(result),
            Self::Road { stream, .. } => {
                let _ = stream.shutdown(Shutdown::Both);
                result
            }
        }
    }
}

/// A connection on which the other computer has answered.
struct Answered {
    carrier: Carrier,
    reader: File,
    writer: File,
    epoch: String,
}

/// The way by which the road led nowhere the last time, and SSH did: it is
/// left out until it was tried beside (`follow`), or that computer has another
/// one. A process holds one link.
static LED_NOWHERE: Mutex<Option<Way>> = Mutex::new(None);

fn led_nowhere() -> MutexGuard<'static, Option<Way>> {
    LED_NOWHERE.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Connects, over the road where that computer said how it is found there,
/// and else over SSH; none where the person stopped it meanwhile. One `beside`
/// another link says which Moonship is there only as it takes the place of
/// that.
fn dial(host: &Host, paths: &Paths, stop: Option<&UnixDatagram>, beside: bool) -> io::Result<Option<Answered>> {
    let until = Instant::now() + DIAL;
    let way = by_road::way(host).filter(|way| led_nowhere().as_ref() != Some(way));
    // What is wrong there is no word for a person, whom SSH tells the same.
    if let Some(way) = &way
        && let Ok(answered) = dial_road(host, paths, way, stop)
    {
        return Ok(answered);
    }
    let answered = dial_ssh(host, paths, stop, beside, until);
    *led_nowhere() = way.or_else(|| led_nowhere().take()).filter(|_| matches!(answered, Ok(Some(_))));
    answered
}

/// Reaches the computer on a thread beside, so that a person who stops the
/// link meanwhile is heard at once.
fn dial_road(host: &Host, paths: &Paths, way: &Way, stop: Option<&UnixDatagram>) -> io::Result<Option<Answered>> {
    let ((rings, bell), (tell, told)) = (UnixStream::pair()?, mpsc::channel());
    let there = way.clone();
    std::thread::Builder::new().name("link-road".into()).spawn(move || {
        let _ = tell.send(by_road::reach(&there));
        drop(bell);
    })?;
    let events = sys::Kqueue::new()?;
    for fd in std::iter::once(rings.as_raw_fd()).chain(stop.map(AsRawFd::as_raw_fd)) {
        events.change(fd as usize, sys::EVFILT_READ, sys::EV_ADD, 0)?;
    }
    let until = Instant::now() + ROAD;
    let mut ready = [EVENT; 4];
    loop {
        let left = until.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(io::ErrorKind::TimedOut.into());
        }
        let n = events.wait(&mut ready, Some(left))?;
        if stop.is_some_and(|stop| ready[..n].iter().any(|e| e.ident == stop.as_raw_fd() as usize) && stops(stop)) {
            return Ok(None);
        }
        if ready[..n].iter().any(|e| e.ident == rings.as_raw_fd() as usize) {
            break;
        }
    }
    let reached = told.recv().map_err(io::Error::other)??;
    // The same computer as over SSH, whichever of the two came first.
    let epoch = paths.check(&reached.hello)?;
    reached.is_known(host);
    let version = Arc::new(OnceLock::new());
    if let Some(there) = reached.version {
        let _ = version.set(there);
    }
    let end = |stream: &UnixStream| stream.try_clone().map(|stream| File::from(OwnedFd::from(stream)));
    let (reader, writer) = (end(&reached.stream)?, end(&reached.stream)?);
    Ok(Some(Answered { carrier: Carrier::Road { stream: reached.stream, version }, reader, writer, epoch }))
}

fn dial_ssh(host: &Host, paths: &Paths, stop: Option<&UnixDatagram>, beside: bool, until: Instant) -> io::Result<Option<Answered>> {
    let mut ssh = Ssh::dial(host, (!beside).then(|| paths.file("version")))?;
    let result = (|| {
        let mut reader = File::from(OwnedFd::from(ssh.child.stdout.take().unwrap()));
        let writer = File::from(OwnedFd::from(ssh.child.stdin.take().unwrap()));
        let events = sys::Kqueue::new()?;
        for fd in std::iter::once(reader.as_raw_fd()).chain(stop.map(AsRawFd::as_raw_fd)) {
            events.change(fd as usize, sys::EVFILT_READ, sys::EV_ADD, 0)?;
        }
        let mut hello = [0; HELLO];
        let (mut got, mut before) = (0, 0);
        let mut ready = [EVENT; 4];
        while got < HELLO {
            if Instant::now() >= until {
                return Err(io::Error::new(io::ErrorKind::TimedOut, "SSH handshake timed out"));
            }
            let n = events.wait(&mut ready, Some(until.saturating_duration_since(Instant::now())))?;
            // Asked to try now, it does.
            if stop.is_some_and(|stop| ready[..n].iter().any(|e| e.ident == stop.as_raw_fd() as usize) && stops(stop)) {
                return Ok(None);
            }
            if !ready[..n].iter().any(|e| e.ident == reader.as_raw_fd() as usize) {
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
        Ok(Some((reader, writer, epoch))) => Ok(Some(Answered { carrier: Carrier::Ssh(ssh), reader, writer, epoch })),
        Ok(None) => ssh.over(Ok(None)),
        Err(e) => ssh.over(Err(e)),
    }
}

/// Carries what goes over a connection for as long as it lasts, and over the
/// one that took its place: true where the person stopped it. `from`: its
/// socket, and the link whose place it takes itself.
fn carry(host: &Host, answered: Answered, paths: &Paths, stop: &UnixDatagram, from: Option<(UnixListener, Before)>) -> io::Result<bool> {
    let Answered { carrier, reader, writer, epoch } = answered;
    let (turn, version) = (Turn::new()?, carrier.told());
    let way = match &carrier {
        Carrier::Ssh(ssh) => Some(ssh.way.clone()),
        Carrier::Road { .. } => None,
    };
    std::thread::scope(|scope| {
        let mut next = None;
        let result = (|| {
            let (clients, before) = match from {
                Some((clients, before)) => (clients, Some(before)),
                None => (paths.listen(&epoch)?, None),
            };
            clients.set_nonblocking(true)?;
            if let Some(version) = version.get() {
                let _ = fs::write(paths.file("version"), version.to_string());
            }
            let local = Local {
                clients,
                stop,
                turn: &turn,
                before,
                paths,
                epoch: epoch.clone(),
            };
            paths.goes_by(way.is_none());
            paths.publish(&format!("online {epoch}"))?;
            next = std::thread::Builder::new().name("link-next".into()).spawn_scoped(scope, || follow(host, paths, stop, &epoch, &version, &turn, way)).ok();
            mux::run(reader, writer, mux::Side::Client(&local))
        })();
        let result = carrier.over(result);
        turn.end(matches!(result, Ok(true)));
        let Some(next) = next else { return result };
        // It may be connecting just now.
        let given = turn.next();
        if given.is_none() && !next.is_finished() && result.is_err() {
            let _ = paths.publish("retrying");
        }
        drop(given);
        next.join().ok().flatten().unwrap_or(result)
    })
}

/// Looks after the other end of a link. That lives as long as its connection,
/// over an update of its computer too, and then knows less than the Moonship
/// there. So another link is begun beside, and takes in what is asked from
/// then on, and what a window listens to and types. The rest goes on where it
/// is: a message on its way, a step of Git, a page. How that one ended, where
/// it came to one.
///
/// A link over SSH goes over to the road in the same way, as soon as that
/// computer has said that it is found there: `way`, where it goes over SSH.
fn follow(host: &Host, paths: &Paths, stop: &UnixDatagram, epoch: &str, version: &OnceLock<Version>, turn: &Turn, way: Option<Arc<AtomicBool>>) -> Option<io::Result<bool>> {
    // Two links listen from here on, each with one of its own.
    let stop = &stop.try_clone().ok()?;
    let mut rest = turn.looks;
    let mut looks = Instant::now() + rest;
    let mut tries = way.map(Tries::new);
    loop {
        let next = tries.as_ref().map_or(looks, |tries| looks.min(tries.at));
        if turn.wait(next.saturating_duration_since(Instant::now())).is_some() {
            return None;
        }
        let pressed = turn.now.swap(false, Ordering::AcqRel);
        if let Some(tries) = &mut tries
            && let Some(way) = tries.due(host, pressed)
            && let Ok(led) = Next::begin()
        {
            let answered = dial_road(host, paths, &way, Some(stop));
            *led_nowhere() = answered.is_err().then_some(way);
            if let Ok(Some(next)) = answered {
                let as_good = next.epoch == epoch && next.carrier.version() >= version.get().copied();
                match goes_over(host, paths, stop, turn, next, as_good, led) {
                    Goes::Stopped => return None,
                    Goes::Over(result) => return Some(result),
                    Goes::Stays => {}
                }
            }
        }
        if !pressed && Instant::now() < looks {
            continue;
        }
        looks = Instant::now() + rest;
        // One that nobody uses is no reason to ask. Its next user is, and so is
        // whoever has just put a newer Moonship there.
        if !pressed && !turn.used.load(Ordering::Acquire) {
            rest = turn.looks;
            looks = Instant::now() + rest;
            continue;
        }
        let Some(&was) = version.get() else {
            // It says no version, and so none that is newer.
            tries.as_ref()?;
            continue;
        };
        if serves(&paths.socket(epoch)).is_none_or(|now| now <= was) {
            continue;
        }
        // Where nothing comes of it, it is left alone for longer each time.
        rest = (rest * 6).min(AT_MOST);
        looks = Instant::now() + rest;
        let Ok(led) = Next::begin() else { continue };
        let Ok(Some(next)) = dial(host, paths, Some(stop), true) else { continue };
        let better = next.epoch == epoch && next.carrier.version().is_some_and(|next| next > was);
        match goes_over(host, paths, stop, turn, next, better, led) {
            Goes::Stopped => return None,
            Goes::Over(result) => return Some(result),
            Goes::Stays => {}
        }
    }
}

/// What came of another link beside this one.
enum Goes {
    /// A person ended the link meanwhile.
    Stopped,
    /// This one goes on alone.
    Stays,
    /// The other one took its place, and ended so.
    Over(io::Result<bool>),
}

/// Has `next` take the place of the link there is, where that is `better`.
fn goes_over(host: &Host, paths: &Paths, stop: &UnixDatagram, turn: &Turn, next: Answered, better: bool, (on, before): (Next, Before)) -> Goes {
    match turn.wait(Duration::ZERO) {
        Some(true) => return Goes::Stopped,
        // It broke meanwhile, and this one goes on in any case.
        Some(false) => {}
        None if better => {}
        None => return Goes::Stays,
    }
    // The link there is may end at once from here on, and waits until this
    // one has its socket: there is always one for whoever comes.
    let clients = {
        let mut place = turn.next();
        let Ok(clients) = paths.listen(&next.epoch) else { return Goes::Stays };
        *place = Some(on);
        clients
    };
    turn.ring();
    let result = carry(host, next, paths, stop, Some((clients, before)));
    turn.over.store(true, Ordering::Release);
    turn.ring();
    Goes::Over(result)
}

/// When a link over SSH looks for the road.
struct Tries {
    at: Instant,
    /// How long it waits after the next one that leads nowhere.
    rest: Duration,
    since: Instant,
    /// That computer has said that it is there, which was not tried yet.
    told: Arc<AtomicBool>,
}

impl Tries {
    const SOON: Duration = Duration::from_millis(200);
    const REST: Duration = Duration::from_secs(15);

    fn new(told: Arc<AtomicBool>) -> Self {
        let now = Instant::now();
        Self { at: now + Self::SOON, rest: Self::REST, since: now, told }
    }

    /// The way, where it is to be tried now: at once where that computer says
    /// it, or a person asks for it.
    fn due(&mut self, host: &Host, pressed: bool) -> Option<Way> {
        let now = Instant::now();
        // That computer may have to begin what answers there, and says it only
        // then.
        let settles = self.since.elapsed() < SETTLES;
        if self.told.swap(false, Ordering::AcqRel) || pressed || now >= self.at && !settles {
            self.at = now + self.rest;
            self.rest = (self.rest * 4).min(AT_MOST);
            return by_road::way(host);
        }
        if now >= self.at {
            self.at = now + if settles { Self::SOON } else { Self::REST };
        }
        None
    }
}

/// The version of the Core that a link leads to.
fn serves(socket: &Path) -> Option<Version> {
    let mut core = UnixStream::connect(socket).ok()?;
    core.reads_within(Some(SAYS)).ok()?;
    match cli::exchange(&mut core, &Request::CoreVersion).ok()? {
        Reply::Text { text } => crate::before::said(&text),
        _ => None,
    }
}

/// Why a link ended whose login has: no account is known there any more, so
/// ssh would fail for ever. The next window begins it anew.
const LOGIN_ENDED: &str = "the login it was connected in has ended";

/// For whom a link is begun.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Begun {
    /// Somebody waits for it: where the first try fails they hear why, and
    /// it ends, unless a person wants that computer connected.
    Asked,
    /// It was there before, as in a login that has ended: it goes on trying
    /// where the first try fails, as right after a log-in no network may be
    /// there yet.
    Again,
    /// A person wants it, and nobody held it.
    Wanted,
}

/// Keeps the link to `host` until it is stopped.
pub fn supervise(host: &Host, begun: Begun) -> io::Result<()> {
    crate::apart::for_itself();
    let paths = Paths::for_host(host)?;
    let Some(lock) = paths.claim()? else { return Ok(()) };
    paths.settle();
    hold(&paths, lock, begun, None)
}

/// Takes the place of a link that another Moonship began, as the one before
/// an update. That one goes on until the other computer has answered this
/// one: what goes over the link stops for a moment only, and nothing does
/// where this one gets no answer. One that has no connection just then has
/// nothing to lose, and gives way at once.
pub fn take_over(host: &Host) -> io::Result<()> {
    crate::apart::for_itself();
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
    let answered = if matches!(paths.status(), Status::Online { .. }) { dial(host, &paths, None, false)? } else { None };
    // The person may have disconnected it meanwhile.
    if !paths.of_another_version() {
        return Ok(());
    }
    paths.stop()?;
    let Some(lock) = paths.claim()? else { return Ok(()) };
    drop(turn);
    hold(&paths, lock, Begun::Again, answered)
}

/// Goes on with the link whose `lock` this process has, over the connection
/// the other computer has `answered` on, if there is one: until the person
/// stops it, or another computer than theirs answers.
fn hold(paths: &Paths, lock: File, begun: Begun, mut answered: Option<Answered>) -> io::Result<()> {
    let stop_path = paths.file("stop");
    let _ = fs::remove_file(&stop_path);
    paths.publish("connecting")?;
    let _ = fs::write(paths.file("agent"), std::env::var_os("SSH_AUTH_SOCK").unwrap_or_default().into_vec());
    let stop = UnixDatagram::bind(&stop_path)?;
    stop.set_nonblocking(true)?;
    // From here on whoever stops it finds it. One that was disconnected in the
    // moment before knows it by the person's word alone.
    if begun == Begun::Wanted && !paths.wanted() {
        return paths.publish("offline");
    }
    let mut ever = begun != Begun::Asked;
    let mut rest = Rest::new(&stop)?;
    let mut pace = Pace::new(Instant::now());
    let mut host = paths.host.clone();
    loop {
        rest.look();
        let result = match answered.take() {
            Some(answered) => Ok(Some(answered)),
            // Its address may be another since the last try, and a computer
            // that left the list is held by nobody.
            None => {
                host = paths.host.now().map_err(|why| {
                    let _ = paths.publish(&format!("offline {why}"));
                    io::Error::other(why)
                })?;
                dial(&host, paths, Some(&stop), false)
            }
        };
        let result = match result {
            Ok(Some(answered)) => {
                let there = Instant::now();
                ever = true;
                let result = carry(&host, answered, paths, &stop, None);
                if there.elapsed() > Duration::from_secs(10) {
                    pace.anew(Instant::now());
                }
                result
            }
            Ok(None) => Ok(true),
            Err(e) => Err(e),
        };
        if !matches!(result, Ok(true)) && crate::login::ended() {
            paths.publish(&format!("offline {LOGIN_ENDED}"))?;
            return Err(io::Error::other(LOGIN_ENDED));
        }
        let (reason, why) = match result {
            Ok(true) => break,
            Err(e) => {
                let why = Why::read(&e.to_string());
                if !paths.goes_on(why, ever) {
                    paths.publish(&format!("offline {e}"))?;
                    return Err(e);
                }
                (format!("retrying {e}"), why)
            }
            Ok(false) => ("retrying".to_owned(), Why::Away),
        };
        // A disk that is full keeps no word of it, and ends no link.
        let _ = paths.publish(&reason);
        let mut jitter = [0u8; 1];
        let _ = sys::random(&mut jitter);
        let delay = pace.after(why, Instant::now());
        match rest.wait(delay + delay * u32::from(jitter[0]) / 1024, &mut pace)? {
            Woken::Stopped => break,
            // They see that something comes of it.
            Woken::Asked => drop(paths.publish("connecting")),
            Woken::InTime => {}
        }
    }
    paths.publish("offline")?;
    drop(lock);
    drop(stop);
    Ok(())
}

/// What ends the wait for the next try.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Woken {
    Stopped,
    /// A person asked for it.
    Asked,
    InTime,
}

/// The wait between two tries: a network that changed and a computer that
/// slept cut it short.
struct Rest<'a> {
    stop: &'a UnixDatagram,
    network: Option<sys::Network>,
    events: sys::Kqueue,
}

impl<'a> Rest<'a> {
    fn new(stop: &'a UnixDatagram) -> io::Result<Self> {
        // Without it the next try comes in its time.
        let network = sys::Network::new().ok();
        let events = sys::Kqueue::new()?;
        for fd in std::iter::once(stop.as_raw_fd()).chain(network.as_ref().map(AsRawFd::as_raw_fd)) {
            events.change(fd as usize, sys::EVFILT_READ, sys::EV_ADD, 0)?;
        }
        Ok(Self { stop, network, events })
    }

    /// Whether the network changed since this was last asked, as before each
    /// try: what a try met holds no more once it changed on the way.
    fn look(&self) -> bool {
        self.network.as_ref().is_some_and(sys::Network::changed)
    }

    fn wait(&mut self, delay: Duration, pace: &mut Pace) -> io::Result<Woken> {
        // No clock that counts a wait goes on while the computer sleeps; the
        // one on the wall does.
        const LOOKS: Duration = Duration::from_secs(5);
        const SLEPT: Duration = Duration::from_secs(10);
        // A network that comes tells of it a few times.
        const SETTLES: Duration = Duration::from_millis(300);
        let mut until = Instant::now() + delay;
        let mut slept = false;
        loop {
            let (now, wall) = (Instant::now(), std::time::SystemTime::now());
            if (self.look() || slept) && pace.hurries(now) {
                until = until.min(now + SETTLES);
            }
            let Some(left) = until.checked_duration_since(now).filter(|left| !left.is_zero()) else { return Ok(Woken::InTime) };
            let mut ready = [EVENT; 2];
            let n = self.events.wait(&mut ready, Some(left.min(LOOKS)))?;
            if ready[..n].iter().any(|e| e.ident == self.stop.as_raw_fd() as usize) {
                return Ok(if stops(self.stop) { Woken::Stopped } else { Woken::Asked });
            }
            slept = wall.elapsed().unwrap_or_default().saturating_sub(now.elapsed()) > SLEPT;
        }
    }
}

const EVENT: sys::Kevent = sys::Kevent { ident: 0, filter: 0, flags: 0, fflags: 0, data: 0, udata: 0 };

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
    fn a_host_key_that_changed_is_told_from_one_that_is_not_known() {
        let said = |ssh: &str| diagnostic(ssh.as_bytes(), |_| {});
        assert_eq!(said("No ED25519 host key is known for studio and you have requested strict checking.\r\nHost key verification failed.\r\n"), "Host key verification failed.");
        let line = "@".repeat(59);
        let changed = format!("{line}\r\n@    WARNING: {CHANGED}!     @\r\n{line}\r\nIT IS POSSIBLE THAT SOMEONE IS DOING SOMETHING NASTY!\r\nHost key verification failed.\r\n");
        assert_eq!(said(&changed), format!("{CHANGED}. Host key verification failed."));
    }

    /// Whatever the shell there says of its computer, and in whatever moment:
    /// it was shown to a person as the reason why no Moonship answers.
    #[test]
    fn what_a_computer_says_of_itself_is_never_why_it_cannot_be_reached() {
        let absent = "sh: 1: exec: /usr/bin/moonship: not found";
        for own in ["For Moonship: Linux 10 battery", "For Moonship: Linux x86_64 1 ", "For Moonship: FreeBSD 0 ", "Moonship 0.42.3"] {
            for said in [format!("{own}\n{absent}\n"), format!("{absent}\n{own}\n"), format!("{absent}\n{own}\n{own}\n")] {
                let heard = std::cell::RefCell::new(Vec::new());
                assert_eq!(diagnostic(said.as_bytes(), |line| heard.borrow_mut().push(line.to_owned())), absent, "{said}");
                assert_eq!(*heard.borrow(), [own], "{said}");
            }
        }
        assert_eq!(diagnostic(&b"For Moonship: Darwin 0 \n"[..], |_| {}), "");
    }

    #[test]
    fn a_far_end_that_says_its_way_beside_what_it_is_is_heard_with_both() {
        let way = Way::made_up('b', "192.0.2.7:47762");
        let way = format!("{}{}{}", me::MARK, road::LINE, way.json().text());
        let said = format!("For Moonship: Linux 10 battery\nMoonship 0.58.0\n{way}\n{way}\nConnection closed by studio\n");
        let heard = std::cell::RefCell::new(Vec::new());
        assert_eq!(diagnostic(said.as_bytes(), |line| heard.borrow_mut().push(line.to_owned())), "Connection closed by studio");
        assert_eq!(*heard.borrow(), ["For Moonship: Linux 10 battery", "Moonship 0.58.0", &way]);
    }

    /// As whoever comes back hears it, before anything of a Terminal.
    #[test]
    fn whoever_knows_a_greeting_from_before_hears_whether_it_is_the_same_moonship() {
        let greeting = |device: u8, keeper: u8| {
            let mut own = [keeper; HELLO];
            own[..8].copy_from_slice(MAGIC);
            own[8..24].fill(device);
            own
        };
        let before = greeting(1, 1);
        assert_eq!(proven(&before, &before), (1, true));
        assert_eq!(proven(&before, &greeting(1, 2)), (2, false));
        assert_eq!(proven(&before, &greeting(2, 1)), (3, false));
        let mut none = [0; HELLO];
        none[..8].copy_from_slice(b"MOONKP01");
        assert_eq!(proven(&before, &none), (1, true));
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

/// A greeting, and the link of the computer that says it, saved in `dir`.
#[cfg(test)]
fn greeted(said: u8) -> [u8; HELLO] {
    let mut hello = [said; HELLO];
    hello[..8].copy_from_slice(MAGIC);
    hello
}

#[cfg(test)]
fn linked() -> Paths {
    Paths::for_host(&Host::parse("build", "ops@build", &[]).unwrap()).unwrap()
}

#[test]
fn a_first_connection_that_the_disk_refused_does_not_shut_that_computer_out() {
    crate::alone::at_every_step(
        |dir| fs::create_dir(dir.join("bridges")).unwrap(),
        |_| drop(linked().check(&greeted(7))),
        |_, how| {
            let paths = linked();
            let pinned = fs::read(&paths.pin).ok();
            assert!(pinned.as_ref().is_none_or(|pin| pin == &[7; 16]), "{how}: {pinned:?}");
            paths.check(&greeted(7)).unwrap_or_else(|why| panic!("{how}: {why}"));
            let why = paths.check(&greeted(8)).unwrap_err().to_string();
            assert_eq!(Why::read(&why), Why::Another, "{how}: {why}");
        },
    );
}

#[test]
fn a_pin_that_an_earlier_moonship_left_short_is_that_computers_alone() {
    crate::alone::alone(|dir| {
        fs::create_dir(dir.join("bridges")).unwrap();
        let paths = linked();
        for short in [&[][..], &[7; 5]] {
            fs::write(&paths.pin, short).unwrap();
            paths.check(&greeted(7)).unwrap();
            assert_eq!(fs::read(&paths.pin).unwrap(), [7; 16]);
        }
        for other in [&[8; 5][..], &[8; 16], &[7; 17]] {
            fs::write(&paths.pin, other).unwrap();
            assert_eq!(Why::read(&paths.check(&greeted(7)).unwrap_err().to_string()), Why::Another);
            assert_eq!(fs::read(&paths.pin).unwrap(), other);
        }
        // One that does not read says nothing of who answers.
        fs::remove_file(&paths.pin).unwrap();
        fs::create_dir(&paths.pin).unwrap();
        let why = paths.check(&greeted(7)).unwrap_err().to_string();
        assert!(why.starts_with(KEPT) && Why::read(&why) == Why::Away, "{why}");
    });
}

#[test]
fn a_computer_that_a_person_disconnected_stays_so_while_that_does_not_read() {
    use std::os::unix::fs::PermissionsExt;
    crate::alone::alone(|dir| {
        let host = Host::parse("studio", "studio", &[]).unwrap();
        host.save(false).unwrap();
        fs::write(host.pin().unwrap(), [1; 16]).unwrap();
        let (paths, word) = (Paths::for_host(&host).unwrap(), dir.join("bridges/.studio.link"));
        // One that an earlier Moonship connected kept no word.
        assert_eq!((host.wanted(), paths.wants()), (Ok(None), Some(true)));
        host.want(false).unwrap();
        let may = |mode| fs::set_permissions(&word, fs::Permissions::from_mode(mode)).unwrap();
        may(0);
        assert!(fs::read(&word).is_err(), "this login reads everything");
        paths.settle();
        assert_eq!((paths.wants(), paths.wanted(), paths.dropped()), (None, false, None));
        assert!(host.want(true).is_err());
        may(0o600);
        assert_eq!(host.wanted(), Ok(Some(false)));
        // Nor is a word that is none taken for one.
        fs::write(&word, "").unwrap();
        paths.settle();
        assert_eq!((paths.wants(), fs::read(&word).unwrap().len()), (None, 0));
        host.want(true).unwrap();
        assert_eq!(paths.wants(), Some(true));
    });
}
