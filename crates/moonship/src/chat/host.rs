//! The program in the tab: one loop over its socket and clients, the
//! Terminal's keys, the driver's pipes and the clocks. Nothing here
//! blocks but the wait; the Terminal's transcript is written as items
//! become whole.

use super::drive::Driver;
use super::js::J;
use super::show::Show;
use super::talk::{Talk, UNKEPT, Who};
use crate::down::Down;
use crate::sys::{self, Kevent, Kqueue};
use std::collections::HashMap;
use std::io::{self, Read, Write};
use std::os::fd::{AsRawFd, RawFd};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

pub(super) mod around;
mod place;
mod weighs;
mod takeback;
mod begins;
mod carrying;
mod crossing;
pub(crate) use crossing::{MOVED_ON, STAYS};
mod files;
mod opening;
mod held;
mod front;
mod turning;
mod switching;
pub(super) use switching::environment_of;
mod stands;
mod stops;
mod wrote;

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

/// How long Claude takes at most to go on by itself once work in the
/// background is back.
const GOES_ON: Duration = Duration::from_secs(2);

/// How many times in a row the loop may find a time it waits for passed
/// already, and nothing to read and nothing done once woken: a time that
/// stays in the past would turn it for ever. Past that the loop waits
/// [`HELD_BACK`] at least each time, and a build for tests writes it down
/// in [`TRIPS`] for the test to fail on. A turn whose work took that long
/// is slow, not idle: it counts not.
const IDLE_MAX: u32 = 4;
const HELD_BACK: Duration = Duration::from_millis(100);
/// Where a build for tests writes each time its guard held its loop back,
/// in the runtime folder: a line with the time, the chat, the times that
/// stayed in the past and how many turns were idle.
#[cfg(debug_assertions)]
pub const TRIPS: &str = "chat-guard.log";

/// Writes down that the guard held the loop of `chat` back after `idle`
/// idle turns, with the times of `late` in the past. A release build writes
/// nothing.
#[cfg(debug_assertions)]
fn tripped(chat: &str, socket: &Path, late: &[&str], idle: u32) {
    let line = format!("{} chat {chat} at {}: the times of {} stayed in the past for {idle} idle turns\n", super::js::now_ms() as u64, socket.display(), late.join(", "));
    let path = crate::runtime::Runtime::locate().dir.join(TRIPS);
    if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
        let _ = file.write_all(line.as_bytes());
    }
}

#[cfg(not(debug_assertions))]
fn tripped(_: &str, _: &Path, _: &[&str], _: u32) {}

/// Since sub-agents worked in the background: the agent is told of each that
/// is back and goes on by itself a moment later, maybe more than once. "Done"
/// waits for that moment, so that it is told once.
#[derive(Debug, Default)]
struct Back {
    due: bool,
    since: Option<Instant>,
}

impl Back {
    /// Whether a chat with `agents` at work in the background, or not, whose
    /// last turn is `over` is still to go on.
    fn waits(&mut self, agents: bool, over: bool, now: Instant) -> bool {
        self.due |= agents;
        if agents || !over {
            self.since = None;
            return false;
        }
        if self.due && now < *self.since.get_or_insert(now) + GOES_ON {
            return true;
        }
        *self = Self::default();
        false
    }

    fn wake(&self) -> Option<Instant> {
        self.since.map(|since| since + GOES_ON)
    }
}

#[derive(Debug)]
struct Client {
    stream: UnixStream,
    inbox: Vec<u8>,
    outbox: Vec<u8>,
    /// Past hello: told every line from now on.
    ready: bool,
    who: Who,
    /// The name of a program in a Terminal, as this computer's Core told
    /// who is at the other end: its words go by it, whatever its hello says.
    named: Option<String>,
    /// The name its hello gave.
    said: String,
    /// The process at the other end, and whether the Core's answer of it
    /// is to be asked again (an older Core, or none that answered): and
    /// whether that answer was an older Core's.
    peer: Option<sys::Pid>,
    unsure: bool,
    older: bool,
    /// It said itself that it speaks for a program: nothing takes it back.
    declared: bool,
    /// It said itself that it is a window.
    window: bool,
    writing: bool,
}

/// The socket of Terminal `terminal`'s chat, in the private runtime folder.
pub fn socket_path(terminal: &str) -> PathBuf {
    crate::runtime::Runtime::locate().dir.join("chat").join(format!("{terminal}.sock"))
}

/// Where the chat of a Terminal, with its socket at `path`, says which
/// conversation of its agent it has: what that agent runs outside the
/// Terminal is known by it.
fn session_path(path: &Path) -> PathBuf {
    path.with_extension("session")
}

/// The conversation of its agent the chat in Terminal `terminal` has, once
/// there is one.
pub fn session_of(terminal: u32) -> Option<String> {
    std::fs::read_to_string(session_path(&socket_path(&terminal.to_string()))).ok().filter(|session| !session.is_empty())
}

/// Listens at `path`: a socket of a program that has ended is taken over,
/// one that answers is not, but for one that only follows the Terminal's
/// conversation, which gives way to a chat (`take`). One program at a time
/// looks and binds.
pub fn listen(path: &Path, take: bool) -> Result<UnixListener, String> {
    let runtime = crate::runtime::Runtime::locate();
    runtime.ensure_private().map_err(|e| e.to_string())?;
    let folder = path.parent().ok_or("no folder for the socket")?;
    {
        use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
        std::fs::DirBuilder::new().recursive(true).mode(0o700).create(folder).map_err(|e| e.to_string())?;
        std::fs::set_permissions(folder, std::fs::Permissions::from_mode(0o700)).map_err(|e| e.to_string())?;
    }
    let lock = std::fs::File::open(folder).map_err(|e| e.to_string())?;
    let started = Instant::now();
    while !sys::try_lock(&lock).map_err(|e| e.to_string())? {
        if started.elapsed() > Duration::from_secs(3) {
            return Err("another chat starts in this Terminal".into());
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    if path.exists() {
        if let Ok(mut other) = UnixStream::connect(path).map_err(drop).and_then(|other| if take { Ok(other) } else { Err(()) }) {
            // One that follows goes, and takes its socket with it.
            let _ = other.write_all(b"{\"do\":\"yield\"}\n");
            let gone = Instant::now() + Duration::from_secs(2);
            while path.exists() && Instant::now() < gone {
                std::thread::sleep(Duration::from_millis(10));
            }
            if path.exists() && UnixStream::connect(path).is_ok() {
                return Err("another chat already runs in this Terminal".into());
            }
        } else if UnixStream::connect(path).is_ok() {
            return Err("another chat already runs in this Terminal".into());
        }
        let _ = std::fs::remove_file(path);
    }
    let listener = UnixListener::bind(path).map_err(|e| format!("could not listen at {} ({e})", path.display()))?;
    listener.set_nonblocking(true).map_err(|e| e.to_string())?;
    Ok(listener)
}

/// Whether process `pid` runs Moonship's own program, also after an update
/// replaced its file.
pub(super) fn moonship(pid: sys::Pid) -> bool {
    sys::program_path(pid).and_then(|path| path.file_name().map(|n| n.to_string_lossy().into_owned())).is_some_and(|name| name == "moonship" || name == "moonship (deleted)")
}

/// Whether process `pid` speaks for a program, and so may read, send and
/// stop only: as this computer's Core told `who` it is, the one answer
/// every part reads; or where it runs any program but Moonship's own,
/// through which a person's windows, phones and commands speak.
pub fn inside_as(pid: Option<sys::Pid>, who: crate::who::Who) -> bool {
    pid.is_none_or(|pid| !moonship(pid)) || !who.person()
}

/// What a client of `pid` is, as this computer's Core tells it, or, from a
/// Core of 0.28, as that version judged it (`who::told_and_judged`): whether
/// it speaks for a program, the name its words go by where it is a
/// program, the Core's answer, and who it is then.
fn peer(pid: Option<sys::Pid>) -> (bool, Option<String>, crate::who::Who, crate::who::Who) {
    let (told, who) = crate::who::told_and_judged(pid.and_then(|pid| u32::try_from(pid).ok()));
    let named = match who {
        crate::who::Who::Person => None,
        crate::who::Who::Program(Some(terminal)) => Some(format!("Terminal {terminal}")),
        _ => Some("A program in a Terminal".to_owned()),
    };
    (inside_as(pid, who), named, told, who)
}

pub struct Host {
    talk: Talk,
    driver: Box<dyn Driver>,
    show: Show,
    listener: UnixListener,
    path: PathBuf,
    kq: Kqueue,
    clients: HashMap<RawFd, Client>,
    /// Which waiting message a client has in its field (0.50).
    editors: HashMap<RawFd, String>,
    interactive: bool,
    watched: Vec<RawFd>,
    /// Who asked what is answered later (0.29), by its key.
    later: HashMap<String, RawFd>,
    quiet: Duration,
    /// Since when nothing works, and whether the agent has rested since.
    quiet_since: Option<Instant>,
    rested: bool,
    back: Back,
    /// The program's own file as it was when it started: an update puts
    /// another in its place.
    exe: Option<(PathBuf, u64)>,
    /// What keeps the computer from sleeping while a turn runs.
    awake: crate::awake::Hold,
    /// Whether the settings let this turn keep it awake: read as the turn
    /// begins, so that a change applies from the next one.
    awake_allowed: Option<bool>,
    /// The Terminal's own mode, kept while the chat reads its keys.
    raw: Option<sys::RawMode>,
    /// While the form is Terminal: the agent's own program, in front.
    front: Option<std::process::Child>,
    /// The agent's own program, to start once the chat's agent is proven
    /// gone.
    going: Option<std::process::Command>,
    /// Coming back: the Terminal's program was told to go at the first, and
    /// is killed at the second, if still there.
    leaving_front: Option<Instant>,
    /// What was said in the Terminal, read on a thread of its own.
    reading: Option<std::sync::mpsc::Receiver<Vec<J>>>,
    /// parity (0.29): which conversation the Terminal form held, asked of
    /// the Core on a thread; and the same, still asked after the chat came
    /// back without an answer, or to be gone on in once the chat is quiet.
    holding: Option<held::Holding>,
    late: Option<held::Holding>,
    /// The chat said that this computer's Moonship is of before 0.29.
    earlier_told: bool,
    /// When the chat told the agent's program in front to go, in seconds:
    /// none where it had ended by itself.
    ended_front: Option<u64>,
    /// When the chat gave its Terminal to it: from then on what is typed
    /// there is for it.
    given: Option<Instant>,
    /// When the agent's program in front was started.
    front_begun: Option<std::time::SystemTime>,
    /// The agent's own record of what its program in front holds, read on
    /// a thread while it runs.
    recording: Option<held::Recording>,
    /// Goes on with that program at once where it stops itself (parity).
    keeping: Option<front::Keeping>,
    /// The socket's own file: only it is removed at the end.
    own: Option<u64>,
    /// The conversation of the agent's that was told beside the socket.
    session: String,
    /// A chat starts in the Terminal: this one, which follows, gives way.
    yielded: bool,
    /// Can be read once the Terminal was closed.
    closing: io::PipeReader,
    /// Whether this computer goes down: nothing is noted from then on.
    down: Down,
    /// The checkpoints of its turns, and what is asked of taking back.
    taking: takeback::Taking,
    /// What the agent's own program in the Terminal it follows is asked to
    /// show.
    opens: opening::Opens,
    /// It goes to another folder, or comes back.
    turning: turning::Turning,
    /// What its row says of it in every list.
    stands: stands::Teller,
    /// What the Core knows of it, and is told of it.
    around: around::Around,
    /// How much memory it uses, while the computer is short of it.
    weighs: weighs::Weighs,
    place: place::Place,
    account: switching::Account,
    /// It goes on under another account.
    carrying: carrying::Carrying,
    switching: switching::Switching,
    crossing: crossing::Crossing,
    /// Turns in a row that waited for no time and found nothing to do; and
    /// whether the loop's turn so far took in or told anything.
    idle: u32,
    stirred: bool,
}

fn identity(path: &Path) -> Option<u64> {
    use std::os::unix::fs::MetadataExt;
    std::fs::metadata(path).ok().map(|m| m.ino() ^ (m.dev() << 32))
}

impl Host {
    pub fn new(mut talk: Talk, driver: Box<dyn Driver>, show: Show, listener: UnixListener, path: PathBuf, raw: Option<sys::RawMode>) -> Result<Host, String> {
        let interactive = raw.is_some();
        let kq = Kqueue::new().map_err(|e| e.to_string())?;
        kq.change(listener.as_raw_fd() as usize, sys::EVFILT_READ, sys::EV_ADD, 0).map_err(|e| e.to_string())?;
        if interactive {
            kq.change(0, sys::EVFILT_READ, sys::EV_ADD, 0).map_err(|e| e.to_string())?;
        }
        let closing = sys::hear_hangup().map_err(|e| e.to_string())?;
        kq.change(closing.as_raw_fd() as usize, sys::EVFILT_READ, sys::EV_ADD, 0).map_err(|e| e.to_string())?;
        let quiet = std::env::var("MOONSHIP_CHAT_QUIET_MS").ok().and_then(|ms| ms.parse().ok()).map_or(QUIET, Duration::from_millis);
        let exe = std::env::current_exe().ok().and_then(|path| Some((identity(&path)?, path))).map(|(id, path)| (path, id));
        // One that was killed here had no time to take back what it said.
        let _ = std::fs::remove_file(session_path(&path));
        let taking = takeback::Taking::new(&mut talk, driver.as_ref());
        // A waiting message goes once its files are kept, as one sent does.
        talk.keeps_first = taking.keeps();
        talk.helper = driver.helper();
        talk.of_terminal(&path.file_stem().unwrap_or_default().to_string_lossy());
        Ok(Host {
            taking,
            opens: opening::Opens::default(),
            turning: turning::Turning::default(),
            stands: stands::Teller::default(),
            around: around::Around::of(&path),
            weighs: weighs::Weighs::default(),
            place: place::Place::default(),
            account: switching::Account::default(),
            carrying: carrying::Carrying::default(),
            switching: switching::Switching::default(),
            crossing: crossing::Crossing::default(),
            talk,
            driver,
            show,
            listener,
            kq,
            clients: HashMap::new(),
            editors: HashMap::new(),
            interactive,
            watched: Vec::new(),
            quiet,
            quiet_since: Some(Instant::now()),
            rested: false,
            back: Back::default(),
            exe,
            awake: Default::default(),
            awake_allowed: None,
            raw,
            front: None,
            going: None,
            leaving_front: None,
            own: identity(&path),
            session: String::new(),
            reading: None,
            holding: None,
            late: None,
            earlier_told: false,
            ended_front: None,
            given: None,
            front_begun: None,
            recording: None,
            keeping: None,
            yielded: false,
            later: HashMap::new(),
            closing,
            down: Down::new(),
            path,
            idle: 0,
            stirred: false,
        })
    }

    pub fn run(mut self) -> Result<(), String> {
        let mut events = [EMPTY; 64];
        held::probe();
        self.look_around();
        self.looks_at_its_account(Instant::now());
        self.settle();
        // Whether it was gone back in before this program read it.
        self.look_there();
        // What a chat that followed this conversation in a Terminal could
        // not type there, after what was said: one that gave way to this
        // one has kept it by now.
        self.talk.take_unsent_anew();
        self.settle();
        loop {
            self.watch_driver();
            // Nothing rests or renews while the agent's own program runs in
            // front, or is about to: it is not this program's to end.
            let rest = self.quiet_since.filter(|_| !self.rested && self.front.is_none() && self.going.is_none()).map(|since| since + self.quiet);
            let soon = (self.going.is_some() || self.reading.is_some() || self.holding.is_some() || (self.driver.blocked() && !self.driver.asleep() && !self.driver.waits_for_person()) || self.taking.owed() || self.around.waits()).then(|| Instant::now() + Duration::from_millis(20));
            // An answer that comes late is looked for now and then, while
            // its thread asks, and the conversation to go on in while the
            // turn before still runs: it may end with nothing else to come.
            let later = self.late.as_ref().filter(|late| late.asks() || late.waits()).map(|_| Instant::now() + Duration::from_millis(250));
            // It wants to end, and stays for files.
            let stays = self.driver.over() && self.taking.writes();
            // What ran in the last turn waits for its files, a while at most.
            let ran = self.talk.ran_owed().then(|| Instant::now() + Duration::from_millis(500));
            let wakes = [("talk", self.talk.wake()), ("driver", self.driver.wake().filter(|_| !stays)), ("rest", rest), ("process", super::drive::process::wake()), ("front", self.leaving_front), ("back", self.back.wake()), ("opens", self.opens.wake()), ("stops", self.taking.stops.as_ref().map(stops::Stops::wake)), ("turning", self.turning.wake()), ("carrying", self.carrying.wake()), ("switching", self.switching.wake()), ("crossing", self.crossing.wake()), ("soon", soon), ("later", later), ("ran", ran), ("weighs", self.weighs.wake(self.clients.len())), ("place", self.place.wake(self.clients.len())), ("account", self.account.wake(self.clients.len()))];
            let wake = wakes.iter().filter_map(|(_, at)| *at).min();
            // A message that may go went in the round that let it go, or is
            // looked at again: with nothing else to come it would stay.
            debug_assert!(self.talk.gate || !self.talk.next_goes(self.driver.as_ref()) || wake.is_some_and(|at| at <= Instant::now() + Duration::from_secs(1)), "a message may go, and nothing wakes its chat");
            let mut timeout = wake.map(|at| at.saturating_duration_since(Instant::now()));
            let passed = timeout.is_some_and(|t| t.is_zero());
            if self.idle >= IDLE_MAX {
                timeout = timeout.map(|t| t.max(HELD_BACK));
            }
            let n = self.kq.wait(&mut events, timeout).map_err(|e| e.to_string())?;
            // Woken before any time it waits for, with nothing to read: an
            // interruption, nothing to do.
            if n == 0 && wake.is_none_or(|at| Instant::now() < at) {
                continue;
            }
            // Its agent ends with the computer, not by itself: the chat is cut
            // off, as by a power cut, and says so once it is opened again.
            if self.down.goes() {
                std::process::exit(129);
            }
            self.stirred = false;
            let turned = Instant::now();
            for event in &events[..n] {
                let fd = event.ident as RawFd;
                if event.filter == sys::EVFILT_PROC {
                    if self.front.as_ref().is_some_and(|f| f.id() as usize == event.ident) {
                        self.leaving_front = Some(Instant::now());
                    }
                } else if fd == self.listener.as_raw_fd() {
                    self.accept();
                    // Before the first is answered: what is followed may be
                    // over since the last one left.
                    self.driver.clients(self.clients.len());
                    self.talk.looked_at(self.clients.len());
                    self.talk.read_by(self.clients.len());
                    self.talk.serving_for(self.clients.len());
                    self.talk.tasks_for(self.clients.len());
                } else if fd == self.closing.as_raw_fd() {
                    // The agent's guard ends what is left here.
                    self.talk.closes();
                    self.talk.leaves_kin();
                    self.driver.closed();
                    self.let_go();
                    std::process::exit(129);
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
                } else {
                    // Nobody's any more: kept, it would wake the loop for
                    // ever.
                    let _ = self.kq.change(event.ident, event.filter, sys::EV_DELETE, 0);
                }
            }
            let now = Instant::now();
            super::drive::process::reap(now);
            self.driver.tick(now);
            self.talk.tick(now);
            self.talk.look_within(now, &mut *self.driver);
            self.late_there(now);
            self.forms(now);
            self.begins();
            self.turns(now);
            self.carries();
            self.switches(now);
            self.crosses();
            self.weighs(now);
            self.looks_at_its_place(now);
            if self.account.wake(self.clients.len()).is_some_and(|at| now >= at) {
                self.looks_at_its_account(now);
            }
            self.settle();
            // Never while files are being taken back: they are put back as
            // they were first, and whoever asked is told.
            if (self.yielded || self.driver.over()) && !self.taking.writes() {
                self.talk.leaves_kin();
                return Ok(());
            }
            self.idle = if passed && n == 0 && !self.stirred && turned.elapsed() < HELD_BACK { self.idle + 1 } else { 0 };
            // Written down as it trips, and as the count doubles after.
            if self.idle >= IDLE_MAX && self.idle.is_power_of_two() {
                let late: Vec<&str> = wakes.iter().filter(|(_, at)| at.is_some_and(|at| at <= turned)).map(|(name, _)| *name).collect();
                tripped(&self.talk.chat, &self.path, &late, self.idle);
            }
            self.driver.clients(self.clients.len());
            self.talk.looked_at(self.clients.len());
            self.talk.read_by(self.clients.len());
            self.talk.serving_for(self.clients.len());
            self.talk.tasks_for(self.clients.len());
            if !self.rested && self.front.is_none() && self.going.is_none() && self.quiet_since.is_some_and(|since| now >= since + self.quiet) {
                self.rested = true;
                self.driver.rest();
                self.settle();
                self.replace_if_updated();
            }
        }
    }

    /// Changes the form: the agent's own program in the Terminal, or the
    /// chat; only while nothing runs, unless the turn goes on through it.
    fn form(&mut self, request: &J) -> String {
        let key = request.str("key").unwrap_or_default();
        let result = match request.str("form") {
            Some("terminal") => self.go_to_terminal(),
            Some("chat") => {
                self.come_back();
                Ok(())
            }
            _ => Err("Chat or terminal.".to_owned()),
        };
        match result {
            Ok(()) => J::obj().with("re", key).with("ok", true),
            Err(why) => J::obj().with("re", key).with("error", why),
        }
        .text()
    }

    /// The agent goes on as its own program in the Terminal, from where
    /// the chat is: the chat's agent is proven gone first. The program
    /// still serves windows and phones meanwhile.
    pub fn go_to_terminal(&mut self) -> Result<(), String> {
        if self.front.is_some() {
            return Ok(());
        }
        // One on its way would go to an agent beside the Terminal's own.
        if (self.talk.working() || self.talk.on_its_way()) && !self.driver.keeps() {
            return Err("It works now: stop it first.".into());
        }
        if self.talk.on_its_way() {
            return Err(crate::chat::talk::KEEPING.into());
        }
        if self.going.is_some() || self.leaving_front.is_some() || self.reading.is_some() || self.holding.is_some() {
            return Err("It changes form now: a moment.".into());
        }
        if let Some(away) = self.talk.profile_away() {
            return Err(away.why.clone());
        }
        let mut command = self.driver.terminal()?;
        self.late = None;
        self.ended_front = None;
        self.given = Some(Instant::now());
        // A Core of before would take what it tells for the Terminal's own
        // agent: it tells only to one that keeps it for the chat (parity).
        held::told_to(&mut command);
        self.settle();
        if self.raw.is_some() {
            let _ = self.kq.change(0, sys::EVFILT_READ, sys::EV_DELETE, 0);
        }
        self.raw = None;
        self.show.items(vec![J::obj().with("id", "to-terminal").with("kind", "note").with("tone", "plain").with("text", "It goes on here as its own program; a window or a phone can bring the chat back.")]);
        self.show.pause(true);
        // The form is Terminal from now on; its program starts once the
        // chat's agent is proven gone (`forms`).
        self.going = Some(command);
        self.talk.apply(super::drive::Event::State(J::obj().with("form", "terminal")), self.driver.as_mut());
        self.settle();
        self.forms(Instant::now());
        Ok(())
    }

    /// What a change of form waits for, looked at from the loop: the
    /// chat's agent gone, the Terminal's program gone, what was said there
    /// read.
    fn forms(&mut self, now: Instant) {
        if self.going.is_some() && !super::drive::process::leaving() {
            let mut command = self.going.take().unwrap();
            self.front_begun = Some(std::time::SystemTime::now());
            match sys::in_front(&mut command) {
                Ok(child) => {
                    let _ = self.kq.change(child.id() as usize, sys::EVFILT_PROC, sys::EV_ADD | sys::EV_ONESHOT, sys::NOTE_EXIT);
                    // What it holds, in its own record, read meanwhile (parity).
                    self.record_front(child.id());
                    self.keeping = Some(front::Keeping::of(child.id()));
                    self.front = Some(child);
                }
                Err(e) => {
                    self.show.pause(false);
                    self.show.items(vec![J::obj().with("id", "error").with("kind", "note").with("tone", "bad").with("text", format!("It did not start ({e})."))]);
                    self.talk.apply(super::drive::Event::State(J::obj().with("form", J::Null)), self.driver.as_mut());
                }
            }
        }
        if let Some(until) = self.leaving_front {
            let gone = self.front.as_mut().is_none_or(|child| child.try_wait().ok().flatten().is_some());
            if gone || now >= until {
                self.leaving_front = None;
                self.finish_back();
            }
        }
        self.held_heard();
        if let Some(reading) = &self.reading {
            match reading.try_recv() {
                Ok(mut items) => {
                    self.reading = None;
                    // What could not be read is not known: going on at a
                    // reset is off for the turn its plan stopped.
                    let unread = items.iter().any(|item| item.flag("unread"));
                    items.retain(|item| !item.flag("unread"));
                    // Turns that came in whole, begun in the Terminal form
                    // shown last and ended there (0.29): not one of a
                    // conversation shown from its start.
                    let shown = self.front_begun.and_then(|at| at.duration_since(std::time::UNIX_EPOCH).ok()).map(|at| at.as_millis() as f64);
                    let typed: Vec<String> = items
                        .iter()
                        .filter(|i| i.str("kind") == Some("turn") && i.get("end").is_some() && shown.is_some_and(|shown| i.num("began").is_some_and(|began| began >= shown)))
                        .filter_map(|i| i.str("id").map(str::to_owned))
                        .collect();
                    self.talk.import(items);
                    self.typed(&typed);
                    if unread {
                        self.talk.going_unread();
                    }
                    self.talk.apply(super::drive::Event::State(J::obj().with("form", J::Null)), self.driver.as_mut());
                    self.settle();
                    // An update that came meanwhile takes over now.
                    self.replace_if_updated();
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.reading = None;
                    self.talk.going_unread();
                    self.talk.apply(super::drive::Event::State(J::obj().with("form", J::Null)), self.driver.as_mut());
                }
            }
        }
    }

    /// Back to the chat: the Terminal's program is ended the same way, the
    /// Terminal taken back, and what was said there read in.
    fn come_back(&mut self) {
        if self.going.take().is_some() {
            // It had not started yet: the chat it stays.
            self.show.pause(false);
            self.talk.apply(super::drive::Event::State(J::obj().with("form", J::Null)), self.driver.as_mut());
            return;
        }
        let Some(pid) = self.front.as_ref().map(std::process::Child::id) else { return };
        if self.leaving_front.is_none() {
            // Whether it ended by itself, before it is told to (parity).
            self.heed(pid);
            // TERM now; the loop kills it after the grace, if need be.
            let _ = sys::signal_group(pid as sys::Pid, sys::SIGTERM);
            self.leaving_front = Some(Instant::now() + super::drive::process::GRACE);
        }
    }

    /// The Terminal's program is gone, or past its grace: the Terminal is
    /// taken back, and what was said there is read on a thread.
    fn finish_back(&mut self) {
        let Some(mut child) = self.front.take() else { return };
        if child.try_wait().ok().flatten().is_none() {
            let _ = sys::signal_group(child.id() as sys::Pid, sys::SIGKILL);
            let _ = child.wait();
        }
        self.keeping = None;
        let _ = sys::foreground(0, sys::own_group());
        if self.interactive || sys::window_size(0).is_ok() {
            self.raw = sys::RawMode::editor(0).ok();
            if self.raw.is_some() {
                self.interactive = true;
                let _ = self.kq.change(0, sys::EVFILT_READ, sys::EV_ADD, 0);
            }
        }
        self.show.pause(false);
        // Which conversation it held, then what was said there (parity).
        self.ask_held(child.id());
    }

    /// Quiet, and the app was updated meanwhile: the program goes on as the
    /// new one, in place, from the journal. Not while a message goes to the
    /// agent, or waited and goes now: once it is quiet again.
    fn replace_if_updated(&mut self) {
        if self.quiet_since.is_none() || self.turning.busy() || self.carrying.busy() || self.crossing.busy() || self.switching.busy() {
            return;
        }
        let Some((path, id)) = self.exe.as_ref().filter(|_| !self.driver.follows()) else { return };
        if identity(path).is_none_or(|now| now == *id) || !self.talk.hands_over() {
            return;
        }
        use std::os::unix::ffi::OsStrExt;
        let env: Vec<std::ffi::CString> = std::env::vars_os()
            .filter_map(|(k, v)| std::ffi::CString::new([k.as_bytes(), b"=", v.as_bytes()].concat()).ok())
            .collect();
        self.renewed(&env, None);
    }

    /// This program goes on as the one that lies at its path now, in place and
    /// with `env`, from the journal, and as `how` says where that is another
    /// way than after an update: with the agent's own program in the Terminal
    /// again, or with its agent at once. It comes back only where it could
    /// not, and then goes on itself.
    fn renewed(&mut self, env: &[std::ffi::CString], how: Option<&str>) {
        use std::ffi::CString;
        use std::os::unix::ffi::OsStrExt;
        let Some((path, _)) = self.exe.as_ref() else { return };
        let (Ok(program), Ok(chat)) = (CString::new(path.as_os_str().as_bytes()), CString::new(self.talk.chat.as_str())) else { return };
        let mut argv = vec![program.clone(), CString::new("chat").unwrap(), CString::new("--open").unwrap(), chat, CString::new("--renew").unwrap()];
        argv.extend(how.map(|how| CString::new(how).unwrap()));
        self.awake(false);
        self.talk.kept();
        // What the disk did not take yet is nowhere but here.
        if !self.talk.hands_over() {
            eprintln!("moonship: this chat could not be taken over by a new program ({UNKEPT})");
            return;
        }
        let _ = std::fs::remove_file(&self.path);
        let error = sys::exec(&program, &argv, env);
        // It could not: this one goes on.
        eprintln!("moonship: this chat could not be taken over by a new program ({error})");
        let _ = listen(&self.path, true).map(|listener| {
            let _ = self.kq.change(listener.as_raw_fd() as usize, sys::EVFILT_READ, sys::EV_ADD, 0);
            self.listener = listener;
        });
        self.own = identity(&self.path);
    }

    /// Keeps the computer awake while a turn runs, where the settings let
    /// agents do so; it may still sleep when its lid is closed on battery.
    fn awake(&mut self, on: bool) {
        if !on {
            self.awake_allowed = None;
            self.awake.end();
        } else if !self.awake.held() && *self.awake_allowed.get_or_insert_with(crate::awake::allowed) {
            self.awake.start();
        }
    }

    /// Waits on the descriptors the driver has now. A new agent's pipes
    /// may have the numbers its last one had, whose closing took them off
    /// the queue: each is added again every round, which costs nothing. One
    /// the driver has no more may be a client's by now, who came in the round
    /// it closed in: that one is heard on.
    fn watch_driver(&mut self) {
        let fds = self.driver.fds();
        for &fd in self.watched.iter().filter(|fd| !fds.contains(fd) && !self.clients.contains_key(fd)) {
            let _ = self.kq.change(fd as usize, sys::EVFILT_READ, sys::EV_DELETE, 0);
        }
        for &fd in &fds {
            let _ = self.kq.change(fd as usize, sys::EVFILT_READ, sys::EV_ADD, 0);
        }
        self.watched = fds;
    }

    /// The socket goes, with what was said beside it; one another program
    /// took over is that one's.
    fn let_go(&self) {
        if self.own.is_some() && identity(&self.path) == self.own {
            let _ = std::fs::remove_file(&self.path);
            if !self.session.is_empty() {
                let _ = std::fs::remove_file(session_path(&self.path));
            }
        }
    }

    /// Says beside the socket which conversation of its agent this is, once
    /// that changes: the Core knows by it whose a command is that Codex's
    /// server runs. For one that follows, the Terminal's program said it. And
    /// again once it is not there any more: a Mac takes what nobody has written
    /// for three days out of its folder for temporary files, each night.
    fn tell_session(&mut self) {
        let session = self.talk.head.str("session").unwrap_or_default();
        let gone = || !session.is_empty() && !session_path(&self.path).exists() && identity(&self.path) == self.own;
        if !self.driver.follows() && (session != self.session || gone()) {
            self.session = session.to_owned();
            let _ = std::fs::write(session_path(&self.path), session);
        }
    }

    /// Before a message begins a turn: an agent that has other MCP servers
    /// than the person's list gives it now, and takes them only as it begins,
    /// rests where nothing of it runs, and begins again for the message. Where
    /// its profile was removed since, the message waits.
    fn freshen(&mut self) {
        if self.talk.profile_away().is_none() {
            self.looks_at_its_account(Instant::now());
        }
        if !self.talk.working() && !self.driver.busy() && self.driver.outdated() {
            self.driver.rest();
        }
    }

    /// Takes in what the driver told, then tells everyone what changed.
    fn settle(&mut self) {
        // Going on at a reset waits as a message does, and asks as one.
        self.talk.go_on_if_due(self.driver.as_mut());
        self.talk.sign_in_due(self.driver.as_mut());
        self.talk.compact_while_idle(self.driver.as_mut());
        self.talk.serve(self.driver.as_ref());
        self.talk.looks_at_tasks();
        self.talk.choose_for_next(self.driver.as_mut());
        if self.talk.next_goes(self.driver.as_ref()) {
            self.freshen();
        }
        // A message held for the last agent to be gone goes once it is.
        if !self.driver.blocked() {
            self.ahead_of_next();
            self.talk.send_next(self.driver.as_mut());
        }
        self.take_in();
        if self.driver.follows() {
            self.talk.take_unsent_anew();
        }
        self.talk.take_unsent_again();
        self.heard();
        // What was not processed goes back to whoever stopped it.
        if self.talk.gives_back(self.driver.as_mut()) {
            self.take_in();
        }
        // The turns that began and ended in what it told go to the
        // checkpoints' thread first, each with what was kept for it.
        self.checkpoints();
        loop {
            self.goes_back_stopped();
            // One that the turn's end let go goes once its files are kept, as
            // one sent while nothing ran (0.29): kept after what came before.
            if !self.driver.blocked() {
                self.ahead_of_next();
                self.talk.send_next(self.driver.as_mut());
            }
            self.talk.rouse(self.driver.as_mut());
            // Files that are back only now let go what waited for them, and
            // nothing else need come that would wake this chat for it.
            if !self.checkpoints() {
                break;
            }
        }
        self.finds_made();
        self.is_listed();
        // A message that waited, and whose files are kept, may find that a
        // repository joined the project: the person is asked about it first.
        // Nothing else need come after that, so the card is taken in here,
        // or it would be seen with whatever stirs the chat next.
        if self.driver.waits_for_person() {
            self.take_in();
        }
        self.tell_session();
        self.around();
        let name = self.talk.head.str("name").unwrap_or_default().to_owned();
        self.show.title(self.talk.title().unwrap_or(&name));
        let working = self.talk.working();
        // A card that waits keeps the agent: it is asked of a person. So does
        // a message that goes next, once its files are kept: the agent would
        // end just before it comes, and in a program that begins anew it
        // would stay behind.
        if working || self.talk.one_goes() || self.driver.busy() || !self.talk.asks().is_empty() || self.talk.signs_in() {
            self.quiet_since = None;
            self.rested = false;
        } else if self.quiet_since.is_none() {
            self.quiet_since = Some(Instant::now());
        }
        // Sub-agents at work in the background keep it awake as a turn does.
        let behind = self.talk.state().num("background").is_some_and(|n| n > 0.0);
        // So does a build or a test there, whose end the agent waits for: a
        // message moves it there, and its turn is over a moment later.
        let waits = behind || self.talk.goes_on_after();
        // And so does what comes before the agent and needs nobody.
        let brings = self.driver.begins().is_some_and(|coming| coming.works());
        // A conversation followed is the Terminal's to keep awake.
        self.awake((working || waits || brings) && !self.driver.follows());
        self.talk.publish_state();
        self.tell_all();
        if self.talk.take_wrote() {
            wrote::tell(&self.path);
        }
        self.stands.tell(&self.path, self.talk.stands());
        // The answers the panels waited for go to whoever asked.
        for (key, line) in self.talk.take_later() {
            let Some(fd) = self.later.remove(&key) else { continue };
            if let Some(client) = self.clients.get_mut(&fd) {
                client.outbox.extend_from_slice(line.as_bytes());
                client.outbox.push(b'\n');
            }
            self.flush(fd);
        }
        self.send_due();
        self.show.items(self.talk.take_shown());
        let state = self.talk.state();
        let ask = state.arr("asks").first().and_then(|id| id.as_str()).and_then(|id| self.talk.item(id));
        let end = self.talk.last_end();
        if self.back.waits(behind, state.str("phase") == Some("quiet") && end.as_deref() == Some("done"), Instant::now()) {
            return;
        }
        if self.talk.compacted_idle() {
            return;
        }
        // Quiet with sub-agents still at work: the last word is to come.
        let words = match state.str("phase") {
            Some("quiet") if behind => self.talk.behind_words(),
            Some("quiet") => self.talk.last_words(),
            _ => None,
        };
        self.show.status(&state, end.as_deref(), ask.as_ref(), words.as_deref(), self.talk.left_running());
    }

    /// Takes in all that the driver told.
    fn take_in(&mut self) {
        for _ in 0..64 {
            let events = self.driver.events();
            if events.is_empty() {
                break;
            }
            self.stirred = true;
            self.hear_all(events);
        }
    }

    /// Tells every client who has joined what changed.
    fn tell_all(&mut self) {
        let lines = self.talk.take_out();
        if lines.is_empty() {
            return;
        }
        self.stirred = true;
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
            // A peer that cannot be told is no person's window. Asked for
            // every chat, also one that runs in no Terminal, as one that
            // follows a conversation, started by a window, does.
            let pid = sys::peer_pid(fd).map(|pid| pid as sys::Pid);
            let (inside, named, told, judged) = peer(pid);
            if self.kq.change(fd as usize, sys::EVFILT_READ, sys::EV_ADD, 0).is_err() {
                continue;
            }
            let who = Who { inside, by: named.clone().unwrap_or_default() };
            let (unsure, older) = (!told.lasting(), judged == crate::who::Who::Older);
            self.clients.insert(fd, Client { stream, inbox: Vec::new(), outbox: Vec::new(), ready: false, who, named, said: String::new(), peer: pid, unsure, older, declared: false, window: false, writing: false });
        }
    }

    /// Asks this computer's Core again who a client is, where its answer
    /// was not to be kept: what the client is now, and whether it is still
    /// taken for a program only as the Core is older. None where nothing
    /// was to be asked.
    fn ask_again(&mut self, fd: RawFd) -> Option<(Who, bool)> {
        let client = self.clients.get_mut(&fd)?;
        if !client.unsure {
            return None;
        }
        let (inside, named, told, who) = peer(client.peer);
        client.unsure = !told.lasting();
        client.older = who == crate::who::Who::Older;
        if !client.declared {
            client.who.inside = inside;
        }
        client.who.by = named.clone().unwrap_or_else(|| client.said.clone());
        client.named = named;
        Some((client.who.clone(), client.older && client.who.inside && !client.declared))
    }

    fn drop_client(&mut self, fd: RawFd) {
        if let Some(client) = self.clients.remove(&fd) {
            self.taking.left(fd);
            self.opens.left(fd);
            self.left_editing(fd);
            self.turning.left(fd);
            // What it waits for is answered to nobody: another client may
            // come by the same number.
            let waits: Vec<String> = self.later.extract_if(|_, asker| *asker == fd).map(|(key, _)| key).collect();
            self.talk.askers_left(&waits);
            self.carrying.left(fd);
            self.switching.left(fd);
            self.carrier_left(fd);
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
            // A chat that starts in the Terminal: one that follows goes.
            if value.str("do") == Some("yield") && self.driver.follows() {
                self.yielded = true;
                return;
            }
            // The Core knows something else of this conversation now.
            if value.str("do") == Some("around") {
                self.look_around();
                if !ready {
                    return self.drop_client(fd);
                }
                continue;
            }
            // A client that speaks for a program in a Terminal says so, as
            // `moonship chat connect` does there: from then on it may only
            // read, send and stop. Nothing makes one a person's again.
            let mut who = who;
            if value.flag("inside") {
                if let Some(client) = self.clients.get_mut(&fd) {
                    client.who.inside = true;
                    client.declared = true;
                }
                who.inside = true;
                if value.get("hello").is_none() && value.get("do").is_none() {
                    continue;
                }
            }
            // Taken for a program only as this computer's Core could not
            // tell yet: asked again for what a program may not do.
            // A message too, as whose it is goes with it.
            let reads = matches!(value.str("do"), Some("stop" | "page" | "item" | "agents" | "commands" | "picture" | "media" | "visual" | "file" | "part"));
            if ready && !reads && let Some(older) = self.ask_again(fd) {
                who = older.0;
                if older.1 && value.str("do") != Some("send") {
                    let key = value.str("key").unwrap_or_default();
                    if let Some(client) = self.clients.get_mut(&fd) {
                        client.outbox.extend_from_slice(J::obj().with("re", key).with("error", crate::who::OLDER).text().as_bytes());
                        client.outbox.push(b'\n');
                    }
                    self.flush(fd);
                    continue;
                }
            }
            if ready {
                let answer = if let Some(answer) = self.switching(fd, &value, &who) {
                    answer
                } else if let Some(answer) = self.turning(fd, &value, &who) {
                    answer
                } else if let Some(answer) = self.crossing(fd, &value, &who) {
                    answer
                } else if let Some(answer) = self.placed(fd, &value, &who) {
                    answer
                } else if let Some(answer) = self.unplanned(fd, &value, &who) {
                    Some(answer)
                } else if let Some(answer) = self.takeback(fd, &value, &who) {
                    answer
                } else if let Some(answer) = self.waited(&value, &who).or_else(|| self.answers_helper(&value, &who)) {
                    answer
                } else if let Some(answer) = self.carrying(fd, &value, &who) {
                    answer
                } else if value.str("do") == Some("form") && !who.inside && super::talk::valid_key(value.str("key").unwrap_or_default()) {
                    Some(self.form(&value))
                } else {
                    if value.str("do") == Some("send") {
                        self.freshen();
                    }
                    let answer = self.talk.request(&who, &value, self.driver.as_mut());
                    if value.str("do") == Some("change") {
                        self.edits(fd, &who, &value);
                    }
                    Some(answer)
                };
                // One answered later goes to whoever asked last by its key:
                // noted before what the request changed goes out, as its
                // answer may be among it.
                // (Takeback's `None` is answered by takeback itself once its
                // work ends.)
                if answer.as_deref() == Some("")
                    && let Some(key) = value.str("key")
                {
                    self.later.insert(key.to_owned(), fd);
                }
                // What the request changed goes first, then its answer.
                self.settle();
                if answer.as_deref() == Some("") {
                    continue;
                }
                if let Some(answer) = answer
                    && let Some(client) = self.clients.get_mut(&fd)
                {
                    client.outbox.extend_from_slice(answer.as_bytes());
                    client.outbox.push(b'\n');
                }
                self.flush(fd);
            } else {
                self.hello(fd, &value);
            }
        }
    }

    /// The answer to words that were to be planned, where a window of before
    /// sends them right behind a `/plan` that was refused to it.
    fn unplanned(&mut self, fd: RawFd, request: &J, who: &Who) -> Option<String> {
        if request.str("do") != Some("send") || !self.clients.get(&fd)?.window {
            return None;
        }
        self.talk.unplanned(who, request.str("key").filter(|key| super::talk::valid_key(key))?)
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
        let lines = self.talk.hello(since.as_ref().map(|(e, n)| (e.as_str(), *n)), last, hello.flag("around"), hello.flag("folded"));
        // What that had told is in its first part already. Nothing new is
        // taken in before it has joined: it would never be told of it.
        self.tell_all();
        let Some(client) = self.clients.get_mut(&fd) else { return };
        // A program in a Terminal is named by its Terminal, never as it says.
        client.who.by = client.named.clone().unwrap_or_else(|| by.clone());
        client.said = by;
        client.window = hello.str("app").is_some_and(|app| app.starts_with("mac ") || app.starts_with("linux "));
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

    /// Sends a message as the Terminal's line does, or what a chat was begun
    /// with.
    pub fn say(&mut self, text: &str) {
        let key = super::journal::new_id().unwrap_or_default();
        let request = J::obj().with("key", key).with("do", "send").with("text", text).with("when", "now");
        let who = Who { inside: true, by: String::new() };
        self.ahead_of(&who, &request);
        self.freshen();
        let answer = self.talk.request(&who, &request, self.driver.as_mut());
        match J::parse(&answer).and_then(|a| a.str("error").map(str::to_owned)) {
            // The line it was typed in is empty by now.
            Some(error) if error == UNKEPT => self.talk.stays_unsent(text, &error, None),
            Some(error) => self.show.items(vec![J::obj().with("id", "error").with("kind", "note").with("tone", "bad").with("text", error)]),
            None => {}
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
        self.come_back();
        self.awake(false);
        self.driver.end();
        // Its journal goes with it: what it had not typed stays, for the
        // next chat of the conversation, before its socket goes; what it
        // ended of what was on its way first.
        if self.driver.follows() {
            for event in self.driver.events() {
                self.talk.apply(event, self.driver.as_mut());
            }
            self.talk.not_changed();
            let session = self.driver.conversation().or_else(|| self.talk.head.str("session").map(str::to_owned)).unwrap_or_default();
            if let Err(why) = self.talk.keep_unsent(&session) {
                eprintln!("moonship: what was not sent could not be kept ({why})");
            }
        }
        self.talk.forget_unsent();
        // A Terminal goes on without the chat that followed it, until the
        // next one says how it stands: with what is kept for that.
        if self.driver.follows() {
            self.stands.last(&self.path, self.talk.leaves_behind());
        }
        self.let_go();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn done_is_told_once_when_the_agent_goes_on_by_itself_after_its_sub_agents() {
        let (mut back, start) = (Back::default(), Instant::now());
        let at = |ms| start + Duration::from_millis(ms);
        // Without work in the background it is told at once.
        assert!(!back.waits(false, true, start));
        assert_eq!(back.wake(), None);
        // The turn is over and they work; they are back; it goes on.
        assert!(!back.waits(true, true, at(10)));
        assert!(back.waits(false, true, at(5000)));
        assert_eq!(back.wake(), Some(at(7000)));
        assert!(!back.waits(false, false, at(5700)));
        // It may go on once more, and then no more.
        assert!(back.waits(false, true, at(9000)) && back.waits(false, true, at(10_999)));
        assert!(!back.waits(false, true, at(11_000)));
        assert_eq!(back.wake(), None);
        // The next turn's end is told at once.
        assert!(!back.waits(false, false, at(20_000)) && !back.waits(false, true, at(21_000)));
    }

    #[test]
    fn a_moonship_whose_file_an_update_replaced_is_still_moonship() {
        let dir = std::env::temp_dir().join(format!("ms-host-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let program = dir.join("moonship");
        // A copy of a program of the system, signed as ours: macOS ends a
        // copy of its own that still carries Apple's signature, with a
        // crash report each time.
        let copy = |to: &std::path::Path| {
            std::fs::copy("/bin/sleep", to).unwrap();
            if cfg!(target_os = "macos") {
                let signed = std::process::Command::new("/usr/bin/codesign").args(["-s", "-", "-f"]).arg(to).output().unwrap();
                assert!(signed.status.success(), "{signed:?}");
            }
        };
        // A new file renamed over the old path, as an update puts it on
        // Linux; and the folder it lies in moved aside, another put in its
        // place and the old one deleted, as an update does with the app on a
        // Mac.
        let over = |_: &std::path::Path| {
            copy(&dir.join("moonship.new"));
            std::fs::rename(dir.join("moonship.new"), &program).unwrap();
        };
        let aside = |dir: &std::path::Path| {
            let stage = dir.with_extension("stage");
            std::fs::rename(dir, &stage).unwrap();
            std::fs::create_dir(dir).unwrap();
            copy(&program);
            std::fs::remove_dir_all(&stage).unwrap();
        };
        for update in [&over as &dyn Fn(&std::path::Path), &aside] {
            copy(&program);
            // A process another test starts that very moment holds the copy
            // open for writing until it runs its own program: tried again.
            let mut child = crate::started::started(|| std::process::Command::new(&program).arg("30").spawn()).unwrap();
            let pid = child.id() as sys::Pid;
            let deadline = crate::patience::patience();
            while !moonship(pid) {
                assert!(Instant::now() < deadline, "{:?}", sys::program_path(pid));
                std::thread::sleep(Duration::from_millis(10));
            }
            // It has its path before it begins: macOS ends one whose file
            // goes in its first milliseconds.
            std::thread::sleep(Duration::from_millis(100));
            update(&dir);
            let after = sys::program_path(pid);
            let still = moonship(pid);
            let _ = child.kill();
            let _ = child.wait();
            assert!(still, "{after:?}");
            std::fs::remove_file(&program).unwrap();
        }
        let _ = std::fs::remove_dir_all(&dir);
        let other = std::process::Command::new("/bin/sleep").arg("30").spawn().unwrap();
        let stranger = moonship(other.id() as sys::Pid);
        let mut other = other;
        let _ = other.kill();
        let _ = other.wait();
        assert!(!stranger);
    }
}
