//! The way of a phone to another computer through this one (ADR 0071): a
//! stream of its own over the road (`by_road`), or a connection of its own
//! over SSH, by the saved route, key and host key of the link to that
//! computer. What goes over it is between the phone and that computer. This
//! one carries the bytes, and looks all along whether the phone may still
//! have the way.
//!
//! Over Moonship Direct this Mac's App begins one for each stream of a phone
//! that asks for it, over the road `moonship-link` does, over SSH the phone
//! does so itself. What sshd begins on a Mac is in the background, where the
//! keys by which a link signs in are locked: there the Core begins another in
//! the person's login, as it does a far end (`carry`), and the one of sshd's
//! carries its bytes.
use super::known::Trouble;
use super::profile::Host;
use super::worker::{self, Paths, Status};
use super::{by_road, carry, listens};
use crate::chat::js::J;
use crate::network::connection::Connection;
use crate::network::message::{self, Way, What};
use crate::network::records::{Record, Records};
use crate::network::{me, phone};
use crate::sys::Waits as _;
use crate::wire::Request;
use crate::{road, runtime::Runtime, sys};
use std::fs::{self, File};
use std::net::Shutdown;
use std::io::{self, Read, Write};
use std::os::fd::{AsFd, AsRawFd, OwnedFd};
use std::os::unix::net::UnixStream;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStderr, Command, ExitCode, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

const USAGE: &str = "moonship bridge through NAME [files | web PORT | reach HOST PORT | servers | devices] --phone ID is how a phone reaches another computer through this one.";

/// How often it is looked whether the phone may still have its way: one that
/// was removed, or that lost the computer, is out within a second.
const LOOKS: Duration = Duration::from_millis(400);

/// How long the other computer has to end what the phone has ended, and to
/// go on answering what the phone has asked and will ask no more of.
const LEAVES: Duration = Duration::from_secs(5);
const ANSWERS: Duration = Duration::from_secs(60);

/// How long a phone may take to say what it wants, where it says so itself.
const SAYS: Duration = Duration::from_secs(20);

/// How the phone is told what came of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Form {
    /// `1` and then the bytes; or `0` and a message that says why not.
    Told,
    /// The same with the numbers 1 and 0, as all is said over the road.
    Numbered,
    /// The bytes alone. Why not is a sentence on standard error, and this
    /// program ends with 1.
    Plain,
}

/// Who asks: the phone with this certificate, which Direct has verified, the
/// one with this key, which came in over the road, or one that signed in over
/// SSH and says who it is.
enum By {
    Pin(String),
    Key(String),
    Id(String),
}

/// The phone's side of it. Nothing that stands before the bytes, or behind
/// them, may be taken for them or lost: no buffer is between.
struct Phone {
    input: File,
    output: File,
    form: Form,
}

/// `moonship bridge through`. All it says is for a phone: a sentence stands
/// alone there.
pub fn run(args: &[&str]) -> ExitCode {
    match begin(args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            eprintln!("{why}");
            ExitCode::FAILURE
        }
    }
}

fn begin(args: &[&str]) -> Result<(), String> {
    // Told to end, as this Mac's App does once the phone is gone, it takes the
    // ssh of the way with it.
    sys::launcher_signals();
    let opened = |fd: io::Result<OwnedFd>| fd.map(File::from).map_err(|e| e.to_string());
    let (input, output) = (opened(io::stdin().as_fd().try_clone_to_owned())?, opened(io::stdout().as_fd().try_clone_to_owned())?);
    let mut phone = Phone { input, output, form: Form::Told };
    let went = match args {
        // For a phone that came over Direct or over the road: what it wants
        // stands in its own message.
        [] => phone.says().and_then(|(by, way)| phone.goes(&by, &way)),
        // For one that signed in over SSH, begun by the Core.
        ["--far", id, way @ ..] => {
            phone.output.write_all(carry::FIRST).map_err(|e| e.to_string())?;
            words(way).and_then(|way| phone.goes(&By::Id((*id).to_owned()), &way))
        }
        [way @ .., "--phone", id] => {
            phone.form = Form::Plain;
            let asks = words(way)?;
            let there = ["through", *id].iter().chain(way).map(|word| (*word).to_owned()).collect();
            match carry::ask(&Request::Network(there)) {
                Some(far) => passes(far),
                None => phone.goes(&By::Id((*id).to_owned()), &asks),
            }
        }
        _ => return Err(USAGE.into()),
    };
    if let (Err(why), Some([_, not])) = (&went, phone.form.words()) {
        let _ = phone.output.write_all(not).and_then(|()| message::send(&mut phone.output, &message::refusal(why)));
    }
    went
}

impl Form {
    /// By which byte the phone hears that the way stands, and by which that it
    /// does not: none where it hears neither.
    fn words(self) -> Option<[&'static [u8]; 2]> {
        match self {
            Self::Told => Some([b"1", b"0"]),
            Self::Numbered => Some([&[1], &[0]]),
            Self::Plain => None,
        }
    }
}

/// Carries what another one here does, which the Core began in the person's
/// login: past what it says first.
fn passes(mut far: UnixStream) -> Result<(), String> {
    let mut told = [0];
    far.read_exact(&mut told).map_err(|_| format!("{} did not answer.", me::name()))?;
    if told != *b"1" {
        let said = message::receive(&mut far).map_err(|_| format!("{} did not answer.", me::name()))?;
        return Err(J::parse(&said).and_then(|told| told.str("why").map(str::to_owned)).unwrap_or(said));
    }
    // That one knows when it is over, and this one after it.
    carry::carry(far, &[], ANSWERS + LEAVES).map_err(|e| e.to_string())
}

/// What a phone asks for, in the words of the command.
fn words(way: &[&str]) -> Result<Way, String> {
    let what = match way {
        [_] | [_, "terminal"] => Some(What::Terminal),
        [_, "files"] => Some(What::Files),
        [_, "servers"] => Some(What::Servers),
        [_, "devices"] => Some(What::Devices),
        [_, "web", port] => numbered(port).map(What::Web),
        [_, "reach", host, port] if message::is_host(host) => numbered(port).map(|port| What::Reach((*host).to_owned(), port)),
        _ => None,
    };
    match (way, what) {
        ([name, ..], Some(what)) if super::profile::named(name) => Ok(Way { computer: (*name).to_owned(), what }),
        _ => Err(USAGE.into()),
    }
}

fn numbered(port: &str) -> Option<u16> {
    port.parse().ok().filter(|port| *port > 0)
}

impl Phone {
    /// The message that comes first over Direct, behind the certificate that
    /// this Mac's App has verified, and over the road, behind the key that
    /// `moonship-link` has seen.
    fn says(&mut self) -> Result<(By, Way), String> {
        let by = match Connection::mine() {
            Some(Connection::Direct(pin)) => By::Pin(pin),
            Some(Connection::Link(key)) => By::Key(key),
            _ => return Err(USAGE.into()),
        };
        if matches!(by, By::Key(_)) {
            self.form = Form::Numbered;
        }
        if !comes(&self.input, SAYS).map_err(|e| e.to_string())? {
            return Err("The phone said nothing.".into());
        }
        let said = message::receive(&mut self.input).map_err(|e| e.to_string())?;
        let way = Way::read(&said).ok_or_else(|| format!("Update Moonship on {} for this.", me::name()))?;
        Ok((by, way))
    }

    /// Makes the way and carries what goes over it, until either side ends it
    /// or the phone may not have it any more.
    fn goes(&mut self, by: &By, way: &Way) -> Result<(), String> {
        crate::who::told(Some(std::process::id())).refuse(phone::CANNOT)?;
        let (here, name) = (me::name(), &way.computer);
        let id = known(by, name, &here)?.id;
        let host = allowed(&id, name, &here)?;
        let paths = Paths::for_host(&host).map_err(|e| e.to_string())?;
        if let Some(trouble) = waits_for_a_person(&paths) {
            return Err(trouble.says(name, &here));
        }
        let made = make(&host, &paths, &way.what, &here)?;
        // It may have lost it meanwhile.
        allowed(&id, name, &here)?;
        // The link may wait for its next try, though that computer answers.
        if !matches!(paths.status(), Status::Online { .. }) {
            paths.hurry();
        }
        let first = [self.form.words().map_or(&[][..], |[stands, _]| stands), &made.first].concat();
        self.output.write_all(&first).map_err(|e| e.to_string())?;
        // From here on every byte is the other computer's.
        self.form = Form::Plain;
        let Some((carrier, reader, writer)) = made.goes_on else { return Ok(()) };
        let _noted = Noted::new(&id, name);
        self.carries(carrier, reader, writer, if matches!(way.what, What::Web(_) | What::Reach(..)) { ANSWERS } else { LEAVES }, || allowed(&id, name, &here).map(drop))
    }

    /// Carries both directions, each as it comes. `leaves` is how long the
    /// other side goes on in silence once the phone says no more.
    fn carries(&self, mut carrier: Carrier, reader: File, writer: File, leaves: Duration, may: impl Fn() -> Result<(), String>) -> Result<(), String> {
        let moved = Arc::new(AtomicU64::new(0));
        let (tell, over) = mpsc::channel();
        let clone = |file: &File| file.try_clone().map_err(|e| e.to_string());
        spawn(clone(&self.input)?, writer, &moved, Over::Phone, tell.clone())?;
        spawn(reader, clone(&self.output)?, &moved, Over::Computer, tell)?;
        let mut left: Option<(Instant, u64)> = None;
        let ended = loop {
            match over.recv_timeout(LOOKS) {
                Ok(Over::Computer) | Err(RecvTimeoutError::Disconnected) => break Ok(()),
                Ok(Over::Phone) => left = Some((Instant::now(), moved.load(Ordering::Relaxed))),
                Err(RecvTimeoutError::Timeout) => {}
            }
            if let Err(why) = may() {
                break Err(why);
            }
            // The phone went away, or its connection did.
            if sys::unread(self.output.as_raw_fd()) {
                break Ok(());
            }
            if let Some((since, before)) = left {
                let now = moved.load(Ordering::Relaxed);
                if now != before {
                    left = Some((Instant::now(), now));
                } else if since.elapsed() > leaves {
                    break Ok(());
                }
            }
        };
        carrier.end();
        ended
    }
}

/// Whether something is there to be read, or its other end is closed, within
/// that time.
fn comes(from: &File, within: Duration) -> io::Result<bool> {
    let until = Instant::now() + within;
    loop {
        let left = until.saturating_duration_since(Instant::now());
        let mut fds = [sys::PollFd { fd: from.as_raw_fd(), events: sys::POLLIN, revents: 0 }];
        if sys::poll(&mut fds, left)? > 0 {
            return Ok(true);
        }
        if left.is_zero() {
            return Ok(false);
        }
    }
}

/// What a phone hears that was not given the computer.
fn withheld(name: &str, here: &str) -> String {
    format!("{here} does not let this phone reach {name}.")
}

/// The phone that asks, as it is kept here. One that has not said yet who it
/// is has no computer either, and hears no more than that: a record that could
/// not be read may be another phone's. Whether it is its own it hears by its
/// first question (`network::phone`), which names it.
fn known(by: &By, name: &str, here: &str) -> Result<Record, String> {
    let unread = |_| format!("What {here} knows of this phone could not be read. Remove the phone there, and connect it again.");
    let records = Records::own()?;
    let record = match by {
        By::Id(id) if message::is_id(id) => records.one(id).map_err(unread)?,
        By::Id(_) => None,
        By::Pin(pin) => records.all().map_err(unread)?.by_pin(pin).cloned(),
        By::Key(key) => records.all().map_err(unread)?.here().into_iter().find(|record| record.link == *key),
    };
    match record {
        Some(record) if record.removed.is_some() => Err(format!("{here} no longer knows this phone.")),
        Some(record) => Ok(record),
        None => Err(withheld(name, here)),
    }
}

/// The computer, where the phone may have it now; else why not.
fn allowed(id: &str, name: &str, here: &str) -> Result<Host, String> {
    let record = known(&By::Id(id.to_owned()), name, here)?;
    let host = Host::load(name).map_err(|_| match Host::saved(name) {
        Ok(_) => Trouble::Unread.says(name, here),
        Err(_) => format!("{here} has no computer called {name} any more."),
    })?;
    if !record.may(name) {
        return Err(withheld(name, here));
    }
    match Paths::for_host(&host).map_err(|e| e.to_string())?.wants() {
        Some(true) => Ok(host),
        Some(false) => Err(format!("{name} is disconnected on {here}.")),
        None => Err(Trouble::Unread.says(name, here)),
    }
}

/// What the link has met that nobody but a person sets right: another
/// computer answers there.
fn waits_for_a_person(paths: &Paths) -> Option<Trouble> {
    match paths.status() {
        Status::Offline(said) | Status::Retrying(said) => Some(Trouble::read(&said)).filter(|trouble| *trouble == Trouble::Another),
        _ => None,
    }
}

/// A way that stands: what the phone reads first, and what carries the rest.
struct Made {
    first: Vec<u8>,
    goes_on: Option<(Carrier, File, File)>,
}

/// What carries a way: ended with it.
enum Carrier {
    Ssh(Ssh),
    /// A stream of the road, which `moonship-link` has.
    Road(UnixStream),
}

impl Carrier {
    fn end(&mut self) {
        match self {
            Self::Ssh(ssh) => ssh.end(),
            Self::Road(stream) => drop(stream.shutdown(Shutdown::Both)),
        }
    }
}

struct Ssh {
    child: Child,
    said: Receiver<Said>,
}

/// What ssh says beside.
enum Said {
    /// The other computer has let this one in.
    In,
    /// All of it, as it ended.
    All(String),
}

impl Ssh {
    /// Runs `command` there, or what `options` name.
    fn begin(host: &Host, paths: &Paths, options: &[&str], command: Option<&str>) -> io::Result<(Self, File, File)> {
        let mut ssh: Command = worker::ssh_with(host, options, command)?;
        // Over SSH nobody has told this process where the keys are.
        if std::env::var_os("SSH_AUTH_SOCK").is_none()
            && let Some(agent) = paths.agent()
        {
            ssh.env("SSH_AUTH_SOCK", agent);
        }
        // In a group of its own: a program that the route goes by is of it.
        let mut child = ssh.process_group(0).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn()?;
        sys::provider_group(child.id() as sys::Pid);
        let (stdin, stdout, stderr) = (child.stdin.take(), child.stdout.take(), child.stderr.take());
        let (tell, said) = mpsc::channel();
        let ssh = Self { child, said };
        let (Some(stdin), Some(stdout), Some(stderr)) = (stdin, stdout, stderr) else { return Err(io::ErrorKind::BrokenPipe.into()) };
        std::thread::Builder::new().name("way-said".into()).spawn(move || hears(stderr, &tell))?;
        Ok((ssh, File::from(OwnedFd::from(stdout)), File::from(OwnedFd::from(stdin))))
    }

    /// Why it ended before it stood: what it said as it did, for which it has
    /// a moment.
    fn trouble(&mut self) -> Cut {
        self.ran(Instant::now() + Duration::from_secs(1));
        self.end();
        let mut said = String::new();
        while let Ok(more) = self.said.recv_timeout(Duration::from_millis(500)) {
            if let Said::All(all) = more {
                said = all;
                break;
            }
        }
        Cut::read(&said)
    }

    /// Whether a command ran there to its end, whatever came of it: with 255
    /// it is ssh that failed.
    fn ran(&mut self, until: Instant) -> bool {
        while Instant::now() < until {
            match self.child.try_wait() {
                Ok(Some(status)) => return status.code().is_some_and(|code| code != 255),
                Ok(None) => std::thread::sleep(Duration::from_millis(5)),
                Err(_) => return false,
            }
        }
        false
    }

    fn end(&mut self) {
        if matches!(self.child.try_wait(), Ok(None)) {
            let _ = sys::signal_group(self.child.id() as sys::Pid, sys::SIGKILL);
        }
        // From here on the number may be another program's.
        sys::provider_group(0);
        let _ = self.child.wait();
    }
}

impl Drop for Ssh {
    fn drop(&mut self) {
        self.end();
    }
}

fn hears(mut pipe: ChildStderr, tell: &Sender<Said>) {
    let (mut buffer, mut last, mut inside) = ([0; 4096], Vec::new(), false);
    while let Ok(n @ 1..) = pipe.read(&mut buffer) {
        let over = (last.len() + n).saturating_sub(16 << 10);
        last.drain(..over.min(last.len()));
        last.extend_from_slice(&buffer[..n]);
        if !inside && String::from_utf8_lossy(&last).contains("Authenticated to ") {
            inside = true;
            let _ = tell.send(Said::In);
        }
    }
    let _ = tell.send(Said::All(String::from_utf8_lossy(&last).into_owned()));
}

/// Why a way does not stand.
enum Cut {
    /// It is tried again, as long as there is time.
    Busy,
    /// That computer has nothing that could tell what runs there.
    Untold,
    /// Its Moonship knows nothing of what is asked for.
    Older,
    Over(Trouble),
}

impl Cut {
    /// From what ssh said as it ended.
    fn read(said: &str) -> Self {
        // sshd there lets only so many knock at once, and drops some of the
        // others before they have said who they are.
        if ["kex_exchange_identification", "banner exchange"].iter().any(|word| said.contains(word)) {
            Self::Busy
        } else {
            Self::Over(Trouble::read(said))
        }
    }
}

impl From<io::Error> for Cut {
    fn from(error: io::Error) -> Self {
        Self::Over(Trouble::read(&error.to_string()))
    }
}

/// Makes a way, in the time that a link would have; or says why not.
fn make(host: &Host, paths: &Paths, what: &What, here: &str) -> Result<Made, String> {
    let until = Instant::now() + worker::DIAL;
    let mut rests = Duration::from_millis(250);
    loop {
        match dial(host, paths, what, until) {
            Ok(made) => return Ok(made),
            Err(Cut::Over(trouble)) => return Err(trouble.says(&host.name, here)),
            Err(Cut::Untold) => return Err(format!("Install lsof on {} to see what runs there.", host.name)),
            Err(Cut::Older) => return Err(format!("Update Moonship on {} for this.", host.name)),
            Err(Cut::Busy) => {
                // Not all of those at the same moment again.
                let mut jitter = [0; 1];
                let _ = sys::random(&mut jitter);
                let pause = rests + rests * u32::from(jitter[0]) / 256;
                if Instant::now() + pause >= until {
                    return Err(Trouble::Silent.says(&host.name, here));
                }
                std::thread::sleep(pause);
                rests *= 2;
            }
        }
    }
}

/// Makes one over the road; none where that leads nowhere.
fn by_road(host: &Host, way: &road::way::Way, what: &What) -> Option<Result<Made, Cut>> {
    let goes_on = |stream: UnixStream| -> io::Result<(Carrier, File, File)> {
        let end = || stream.try_clone().map(|stream| File::from(OwnedFd::from(stream)));
        let (reader, writer) = (end()?, end()?);
        Ok((Carrier::Road(stream), reader, writer))
    };
    let asks = |channel: u8, opening: &[u8]| -> io::Result<(UnixStream, u8)> {
        let stream = by_road::open(way, channel, opening)?;
        let answer = by_road::answer(&stream, ANSWERS_IN)?;
        Ok((stream, answer))
    };
    let place = |there: &str, port: u16| -> io::Result<Made> {
        let mut opening = Vec::new();
        message::send(&mut opening, &J::obj().with("host", there).with("port", u64::from(port)).text())?;
        let (stream, answer) = asks(by_road::REACH, &opening)?;
        // Where nothing answers there the way ends as soon as it stands, as
        // one over SSH does.
        Ok(Made { first: Vec::new(), goes_on: if by_road::is_yes(answer) { Some(goes_on(stream)?) } else { None } })
    };
    if *what == What::Devices {
        let (stream, answer) = asks(by_road::DEVICES, &[]).ok()?;
        let made = if by_road::is_yes(answer) { goes_on(stream).map(|goes_on| Made { first: Vec::new(), goes_on: Some(goes_on) }).map_err(Cut::from) } else { Err(Cut::Older) };
        return Some(made);
    }
    let made = || -> io::Result<Made> {
        match what {
            What::Terminal => {
                let reached = by_road::reach(way)?;
                Ok(Made { first: reached.hello.to_vec(), goes_on: Some(goes_on(reached.stream)?) })
            }
            What::Web(port) => place("localhost", *port),
            What::Reach(there, port) => place(there, *port),
            What::Files | What::Servers => {
                let channel = if *what == What::Files { by_road::FILES } else { by_road::SERVERS };
                let (stream, answer) = asks(channel, &[])?;
                if !by_road::is_yes(answer) {
                    return Err(io::ErrorKind::Unsupported.into());
                }
                if *what == What::Files {
                    return Ok(Made { first: Vec::new(), goes_on: Some(goes_on(stream)?) });
                }
                stream.reads_within(Some(ANSWERS_IN))?;
                let mut first = Vec::new();
                message::send(&mut first, &message::receive(&mut &stream)?)?;
                Ok(Made { first, goes_on: None })
            }
            What::Devices => Err(io::ErrorKind::Unsupported.into()),
        }
    };
    let made = made().ok()?;
    // The same computer as the link has met there.
    let peer = super::known::peer(host);
    let another = *what == What::Terminal && peer.is_some_and(|peer| made.first.get(8..24) != Some(&peer[..]));
    Some(if another { Err(Cut::Over(Trouble::Another)) } else { Ok(made) })
}

/// How long that computer has to do what it was asked over the road: a name
/// it looks up, and a place that lets nobody in, take their time.
const ANSWERS_IN: Duration = Duration::from_secs(13);

fn dial(host: &Host, paths: &Paths, what: &What, until: Instant) -> Result<Made, Cut> {
    // Where the link has to go over SSH just now, so has this one.
    if paths.goes_by_road()
        && let Some(way) = by_road::way(host)
        && let Some(made) = by_road(host, &way, what)
    {
        return made;
    }
    // Says when it is let in: before a word of the program there.
    const TELLS: &str = "-oLogLevel=VERBOSE";
    match what {
        What::Terminal => {
            let (mut ssh, mut reader, writer) = Ssh::begin(host, paths, &[], Some(&worker::serving(host, false, None)))?;
            let Some(first) = greeting(&mut reader, until, &BEGINS, worker::HELLO)? else { return Err(ssh.trouble()) };
            // The same computer as the link has met there.
            let peer = super::known::peer(host);
            if first.starts_with(worker::MAGIC) && peer.is_some_and(|peer| peer != first[8..24]) {
                return Err(Cut::Over(Trouble::Another));
            }
            Ok(Made { first, goes_on: Some((Carrier::Ssh(ssh), reader, writer)) })
        }
        What::Servers => {
            let (mut ssh, mut reader, writer) = Ssh::begin(host, paths, &[], Some(&format!("exec /bin/sh -c '{}'", listens::ASKS)))?;
            drop(writer);
            let mut answer = Vec::new();
            read(&mut reader, until, |more| {
                answer.extend_from_slice(more);
                answer.len() < listens::MOST
            })?;
            let servers = match listens::read(&String::from_utf8_lossy(&answer)) {
                Some(servers) => servers,
                None if ssh.ran(until) => return Err(Cut::Untold),
                None => return Err(ssh.trouble()),
            };
            let mut first = Vec::new();
            message::send(&mut first, &message::servers(&servers))?;
            Ok(Made { first, goes_on: None })
        }
        What::Devices => {
            let (mut ssh, mut reader, writer) = Ssh::begin(host, paths, &[], Some(&worker::devices(host)))?;
            match greeting(&mut reader, until, &[crate::devices::BEGINS], crate::devices::BEGINS.len())? {
                Some(first) => Ok(Made { first, goes_on: Some((Carrier::Ssh(ssh), reader, writer)) }),
                // It ran, and knew no such command; or there is none.
                None if ssh.ran(until) => Err(Cut::Older),
                None => Err(ssh.trouble()),
            }
        }
        What::Files => stands(Ssh::begin(host, paths, &[TELLS, "-s"], Some("sftp"))?, until),
        What::Web(port) => stands(Ssh::begin(host, paths, &[TELLS, "-W", &format!("localhost:{port}")], None)?, until),
        What::Reach(there, port) => stands(Ssh::begin(host, paths, &[TELLS, "-W", &at(there, *port)], None)?, until),
    }
}

/// A name or an address and its port, as ssh is told them. Every
/// `….localhost` is the computer itself, which not every system knows.
fn at(host: &str, port: u16) -> String {
    let plain = host.trim_end_matches('.').to_ascii_lowercase();
    match host {
        _ if plain == "localhost" || plain.ends_with(".localhost") => format!("localhost:{port}"),
        _ if host.contains(':') => format!("[{host}]:{port}"),
        _ => format!("{host}:{port}"),
    }
}

/// Waits until the other computer lets it in. What it says from then on is
/// for the phone.
fn stands((ssh, reader, writer): (Ssh, File, File), until: Instant) -> Result<Made, Cut> {
    match ssh.said.recv_timeout(until.saturating_duration_since(Instant::now())) {
        Ok(Said::In) => Ok(Made { first: Vec::new(), goes_on: Some((Carrier::Ssh(ssh), reader, writer)) }),
        Ok(Said::All(said)) => Err(Cut::read(&said)),
        Err(_) => Err(Cut::Over(Trouble::Silent)),
    }
}

/// How the first words of a far end begin: its greeting, or that it has no
/// Keeper to serve, which the phone knows as well.
const BEGINS: [&[u8]; 2] = [worker::MAGIC, b"MOONKP01"];

/// The first words of the far end, `whole` of them and more, past what an
/// account's shell says before it runs anything; none where it ended before.
fn greeting(reader: &mut File, until: Instant, begins: &[&[u8]], whole: usize) -> Result<Option<Vec<u8>>, Cut> {
    let (mut hello, mut before) = (Vec::new(), 0);
    let ended = read(reader, until, |more| {
        hello.extend_from_slice(more);
        let skip = skips(&hello, begins);
        hello.drain(..skip);
        before += skip;
        hello.len() < whole && before <= worker::GREETING
    })?;
    if before > worker::GREETING {
        return Err(Cut::Over(Trouble::read("incompatible bridge")));
    }
    Ok((!ended).then_some(hello))
}

/// How many of these bytes come before such words, or what may become them.
fn skips(bytes: &[u8], begins: &[&[u8]]) -> usize {
    let begins = |at: usize| begins.iter().any(|words| bytes[at..].starts_with(words) || words.starts_with(&bytes[at..]));
    (0..bytes.len()).find(|&at| begins(at)).unwrap_or(bytes.len())
}

/// Reads what comes until `more` has enough: true where it ended before.
fn read(from: &mut File, until: Instant, mut more: impl FnMut(&[u8]) -> bool) -> Result<bool, Cut> {
    let mut buffer = [0; 4096];
    loop {
        if !comes(from, until.saturating_duration_since(Instant::now()))? {
            return Err(Cut::Over(Trouble::Silent));
        }
        match from.read(&mut buffer) {
            Ok(0) => return Ok(true),
            Ok(n) if more(&buffer[..n]) => {}
            Ok(_) => return Ok(false),
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => return Err(e.into()),
        }
    }
}

/// Which side has said its last.
#[derive(Clone, Copy)]
enum Over {
    Phone,
    Computer,
}

/// Carries one direction on a thread of its own, and tells when it is over.
fn spawn(mut from: File, mut to: File, moved: &Arc<AtomicU64>, whose: Over, tell: Sender<Over>) -> Result<(), String> {
    let moved = moved.clone();
    let carries = move || {
        let mut buffer = vec![0; 64 << 10];
        loop {
            match from.read(&mut buffer) {
                Ok(0) => break,
                Ok(n) => {
                    if to.write_all(&buffer[..n]).is_err() {
                        break;
                    }
                    moved.fetch_add(n as u64, Ordering::Relaxed);
                }
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                Err(_) => break,
            }
        }
        // The other side hears the end of it before anybody else does: over
        // the road, too, whose stream is held elsewhere as well. A pipe knows
        // nothing of it, and is closed.
        if matches!(whose, Over::Phone) {
            let _ = UnixStream::from(OwnedFd::from(to)).shutdown(Shutdown::Write);
        } else {
            drop(to);
        }
        let _ = tell.send(whose);
    };
    std::thread::Builder::new().name("way".into()).spawn(carries).map(drop).map_err(|e| e.to_string())
}

/// A way that is open now, for the map.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Open {
    /// The phone's id, and the name the computer is saved under.
    pub phone: String,
    pub computer: String,
}

/// How the name of the file begins that stands for one, before the number of
/// its process.
const NOTED: &str = "way-";

/// That file, there as long as the way is.
struct Noted(PathBuf);

impl Noted {
    /// Without it the way is no worse: it is only not seen on the map.
    fn new(phone: &str, computer: &str) -> Option<Self> {
        let started = sys::process(std::process::id() as sys::Pid)?.started;
        let runtime = Runtime::locate();
        runtime.ensure_private().ok()?;
        let file = runtime.dir.join(format!("{NOTED}{}", std::process::id()));
        fs::write(&file, format!("{started} {phone} {computer}")).ok()?;
        Some(Self(file))
    }
}

impl Drop for Noted {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

/// All that are open. The file of one that was killed goes here.
pub fn open() -> Vec<Open> {
    let noted = |file: &Path| {
        let pid = file.file_name()?.to_str()?.strip_prefix(NOTED)?.parse().ok()?;
        let told = fs::read_to_string(file).ok()?;
        let [started, phone, computer] = told.split(' ').collect::<Vec<_>>()[..] else { return None };
        let lives = sys::process(pid).is_some_and(|process| started.parse() == Ok(process.started));
        if !lives {
            let _ = fs::remove_file(file);
        }
        lives.then(|| Open { phone: phone.to_owned(), computer: computer.to_owned() })
    };
    fs::read_dir(Runtime::locate().dir).into_iter().flatten().flatten().filter_map(|entry| noted(&entry.path())).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_a_phone_asks_for_is_one_of_six_things_of_one_computer() {
        let way = |what| Ok(Way { computer: "studio".into(), what });
        assert_eq!(words(&["studio"]), way(What::Terminal));
        assert_eq!(words(&["studio", "terminal"]), way(What::Terminal));
        assert_eq!(words(&["studio", "files"]), way(What::Files));
        assert_eq!(words(&["studio", "servers"]), way(What::Servers));
        assert_eq!(words(&["studio", "devices"]), way(What::Devices));
        assert_eq!(words(&["studio", "web", "5173"]), way(What::Web(5173)));
        assert_eq!(words(&["studio", "reach", "wiki.acme.example", "443"]), way(What::Reach("wiki.acme.example".into(), 443)));
        for other in [&[][..], &["studio", "web"], &["studio", "web", "0"], &["studio", "web", "65536"], &["studio", "web", "80", "80"], &["studio", "reach", "wiki"], &["studio", "reach", "wiki", "0"], &["studio", "reach", "-oProxyCommand=x", "80"], &["studio", "reach", "a b", "80"], &["studio", "screen"], &["-oProxyCommand=x"], &["../studio"], &["@0a1b2c3d", "files"], &["files", "studio"]] {
            assert!(words(other).is_err(), "{other:?}");
        }
    }

    #[test]
    fn a_place_there_is_told_as_ssh_reads_it() {
        for (host, port, told) in [("wiki", 80, "wiki:80"), ("10.0.0.7", 443, "10.0.0.7:443"), ("fd00::5", 5173, "[fd00::5]:5173"), ("app.LocalHost.", 3000, "localhost:3000")] {
            assert_eq!(at(host, port), told);
        }
    }

    #[test]
    fn a_far_end_is_heard_behind_what_a_shell_says_first() {
        for (bytes, skip) in [
            (&b"MOONBR01\x01"[..], 0),
            (b"Welcome\nMOONBR01\x01", 8),
            (b"Welcome\nMOONKP01\x01", 8),
            (b"Welcome\nMOON", 8),
            (b"MOOMOONKP01", 3),
            (b"nothing of it", 13),
            (b"", 0),
        ] {
            assert_eq!(skips(bytes, &BEGINS), skip, "{:?}", String::from_utf8_lossy(bytes));
        }
        assert_eq!(skips(b"Welcome\nMOONDV01\x00", &[crate::devices::BEGINS]), 8);
    }

    #[test]
    fn one_that_sshd_dropped_at_its_door_is_tried_again_and_one_it_refused_is_not() {
        assert!(matches!(Cut::read("kex_exchange_identification: Connection closed by remote host\r\nConnection closed by 192.0.2.7 port 22\r\n"), Cut::Busy));
        assert!(matches!(Cut::read("alex@studio: Permission denied (publickey).\r\n"), Cut::Over(Trouble::Refused)));
        assert!(matches!(Cut::read("ssh: connect to host studio port 22: Connection refused\r\n"), Cut::Over(Trouble::Silent)));
        assert!(matches!(Cut::read("moonship: not found on Linux x86_64\n"), Cut::Over(Trouble::Absent)));
    }
}
