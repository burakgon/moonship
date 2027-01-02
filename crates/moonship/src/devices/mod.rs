//! The simulators and emulators of a computer, seen and used from Moonship's
//! windows, from phones and by agents (docs/adr/0090).
pub mod act;
mod android;
mod apple;
pub mod command;
pub mod device;
mod flow;
pub mod glance;
mod guest;
mod host;
pub mod keep;
mod logs;
pub mod mp4;
mod tool;
pub mod wire;

use crate::chat::js::J;
use crate::runtime::Runtime;
use crate::sys::Waits as _;
use crate::{apart, cli};
use std::fs::File;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::os::fd::AsFd;
use std::os::unix::net::UnixStream;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};
use wire::Said;

const SOCKET: &str = "devices.sock";
const ENDED: &str = "Moonship’s part for simulators and emulators has ended.";
/// What is said once a device was waited for in vain: it may still do it.
pub const SILENT: &str = "The device does not answer.";

/// How the line to a phone begins (`carries`). An account's shell may say
/// something before it runs anything, which is none of it.
pub const BEGINS: &[u8] = b"MOONDV01";

/// What `moonship devices keep` that runs says it is.
fn who() -> Option<u32> {
    let stream = UnixStream::connect(Runtime::locate().dir.join(SOCKET)).ok()?;
    greeted(&stream)
}

fn greeted(stream: &UnixStream) -> Option<u32> {
    stream.reads_within(Some(Duration::from_secs(3))).ok()?;
    // Its first word alone: what follows is for whoever comes in.
    let told = wire::read(&mut &*stream).ok()??;
    stream.reads_within(None).ok()?;
    match told {
        Said::Json(told) if told.str("is") == Some("hello") => told.num("edition").map(|edition| edition as u32),
        _ => None,
    }
}

/// Comes to the process that shows the devices, and begins it where none
/// runs. An older one gives way first.
pub fn connect() -> io::Result<UnixStream> {
    let runtime = Runtime::locate();
    let socket = runtime.dir.join(SOCKET);
    let until = Instant::now() + Duration::from_secs(8);
    let mut begun = None;
    loop {
        if let Ok(stream) = UnixStream::connect(&socket) {
            match greeted(&stream) {
                Some(edition) if edition >= keep::EDITION => return Ok(stream),
                Some(_) => {
                    let _ = wire::say(&mut &stream, &J::obj().with("do", "leave"));
                    begun = None;
                    std::thread::sleep(Duration::from_millis(40));
                }
                None => {}
            }
        } else if begun.is_none_or(|at: Instant| at.elapsed() > Duration::from_secs(3)) {
            begin(&runtime)?;
            begun = Some(Instant::now());
        }
        if Instant::now() > until {
            return Err(io::Error::other("Moonship’s part for simulators and emulators does not start."));
        }
        std::thread::sleep(Duration::from_millis(8));
    }
}

/// The same line to the devices of another computer, over a stream to it.
/// Blocks until it is there.
pub fn over(mut stream: UnixStream) -> io::Result<UnixStream> {
    use crate::wire::{self, Reply, Request};
    stream.reads_within(Some(Duration::from_secs(20)))?;
    wire::send(&mut stream, &Request::Devices { look: false }.encode())?;
    // A far end that does not know this ends the stream.
    let answer = match wire::receive(&mut stream, wire::MAX_FRAME) {
        Err(why) if why.kind() != io::ErrorKind::UnexpectedEof => return Err(why),
        answer => answer.ok().and_then(|answer| Reply::decode(&answer)),
    };
    match answer {
        Some(Reply::Done) => {}
        Some(Reply::Failed { reason }) if reason != "malformed request" => return Err(io::Error::other(reason)),
        _ => return Err(io::Error::other("Moonship there is older than 0.61. Update it to see its simulators and emulators.")),
    }
    stream.reads_within(None)?;
    Ok(stream)
}

/// Shows the devices of this computer to another one, whose words come over
/// `stream`: first whether they can be shown, and then all that both sides say.
pub fn serve(stream: UnixStream, look: bool) {
    let _ = std::thread::Builder::new().name("devices-serve".into()).spawn(move || serves(stream, look));
}

fn serves(mut stream: UnixStream, look: bool) -> io::Result<()> {
    use crate::wire::Reply;
    if look {
        return stream.write_all(&Reply::Text { text: glance::look().json().text() }.encode());
    }
    let devices = match connect() {
        Ok(devices) => devices,
        Err(why) => return stream.write_all(&Reply::Failed { reason: why.to_string() }.encode()),
    };
    stream.write_all(&Reply::Done.encode())?;
    asks(stream.try_clone()?, &devices)?;
    let _ = pours(&mut &devices, &mut stream);
    let _ = stream.shutdown(std::net::Shutdown::Both);
    Ok(())
}

/// `moonship bridge devices`: the devices of this computer for a phone, whose
/// words come on standard input. It is begun for one stream of the phone's:
/// by `moonship-link`, by this Mac's App, or by the phone itself over SSH.
pub fn carries() -> io::Result<()> {
    let mut output = File::from(io::stdout().as_fd().try_clone_to_owned()?);
    output.write_all(BEGINS)?;
    let devices = match connect() {
        Ok(devices) => devices,
        Err(why) => return wire::say(&mut output, &J::obj().with("is", "gone").with("why", why.to_string())),
    };
    // `connect` has read it already.
    wire::say(&mut output, &keep::hello())?;
    asks(File::from(io::stdin().as_fd().try_clone_to_owned()?), &devices)?;
    let _ = pours(&mut &devices, &mut output);
    Ok(())
}

/// Hands on what is asked for, on a thread of its own. Once nobody asks any
/// more the whole line is over.
fn asks(mut from: impl Read + Send + 'static, devices: &UnixStream) -> io::Result<()> {
    let mut to = devices.try_clone()?;
    let asks = move || {
        let _ = pours(&mut from, &mut to);
        let _ = to.shutdown(std::net::Shutdown::Both);
    };
    std::thread::Builder::new().name("devices-asks".into()).spawn(asks).map(drop)
}

/// A picture of a screen goes in one piece where it can.
fn pours(from: &mut impl Read, to: &mut impl Write) -> io::Result<()> {
    let mut buffer = vec![0; 64 << 10];
    loop {
        match from.read(&mut buffer) {
            Ok(0) => return Ok(()),
            Ok(n) => to.write_all(&buffer[..n])?,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
    }
}

/// Ends the process that shows them, where one runs. The devices go on.
pub fn leave() {
    if let Ok(stream) = UnixStream::connect(Runtime::locate().dir.join(SOCKET)) {
        let _ = wire::say(&mut &stream, &J::obj().with("do", "leave"));
        let _ = stream.shutdown(std::net::Shutdown::Write);
        // It is gone when nothing comes from it any more.
        let _ = stream.reads_within(Some(Duration::from_secs(2)));
        let _ = io::copy(&mut &stream, &mut io::sink());
    }
}

fn begin(runtime: &Runtime) -> io::Result<()> {
    runtime.ensure_private()?;
    let log = runtime.dir.join("devices.log");
    let exe = crate::beside::own()?;
    let words = ["devices", "keep"];
    if apart::begin(runtime, exe, &words, &log) {
        return Ok(());
    }
    let errors = std::fs::File::create(&log)?;
    let mut child = cli::detached(Command::new(exe).args(words).stdin(Stdio::null()).stdout(Stdio::null()).stderr(errors))?;
    std::thread::Builder::new().name("devices-keep".into()).spawn(move || drop(child.wait())).map(drop)
}

/// One who asks and waits for the answer, as a command does.
pub struct Asks {
    stream: UnixStream,
    from: BufReader<UnixStream>,
    count: u64,
}

impl Asks {
    /// To the devices of this computer, or of the one that `--on` names.
    pub fn new() -> Result<Self, String> {
        let stream = match crate::bridge::selected() {
            Some(there) => there.stream().and_then(over),
            None => connect(),
        };
        let stream = stream.map_err(|why| why.to_string())?;
        let from = BufReader::new(stream.try_clone().map_err(|why| why.to_string())?);
        Ok(Self { stream, from, count: 0 })
    }

    pub fn say(&mut self, told: &J) -> Result<(), String> {
        wire::say(&mut &self.stream, told).map_err(|_| ENDED.to_owned())
    }

    pub fn ask(&mut self, told: J, within: Duration) -> Result<J, String> {
        self.count += 1;
        let mine = self.count as f64;
        self.say(&told.with("ask", self.count))?;
        let until = Instant::now() + within;
        while let Some(said) = self.next(until)? {
            if said.num("answer") == Some(mine) {
                return said.str("failed").map_or(Ok(()), |why| Err(why.to_owned())).map(|()| said);
            }
        }
        Err(SILENT.into())
    }

    /// The next thing that is said, none where nothing is until then.
    pub fn next(&mut self, until: Instant) -> Result<Option<J>, String> {
        while self.comes(until.saturating_duration_since(Instant::now()))? {
            if let Said::Json(told) = self.reads()? {
                return Ok(Some(told));
            }
        }
        Ok(None)
    }

    /// Whether anything comes within that time.
    fn comes(&mut self, within: Duration) -> Result<bool, String> {
        if within.is_zero() {
            return Ok(false);
        }
        self.stream.reads_within(Some(within)).map_err(|why| why.to_string())?;
        match self.from.fill_buf() {
            Ok([]) => Err(ENDED.into()),
            Ok(_) => Ok(true),
            Err(why) if matches!(why.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut | io::ErrorKind::Interrupted) => Ok(false),
            Err(why) => Err(why.to_string()),
        }
    }

    /// What has begun to come, whole.
    fn reads(&mut self) -> Result<Said, String> {
        self.stream.reads_within(Some(Duration::from_secs(20))).map_err(|why| why.to_string())?;
        wire::read(&mut self.from).map_err(|why| why.to_string())?.ok_or_else(|| ENDED.into())
    }
}
