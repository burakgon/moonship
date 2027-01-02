//! `moonship-link`, the program that holds this computer's one connection to
//! each other device. It is asked over a socket in the runtime folder: one
//! line of JSON, one line back, and then the stream, where one was asked for.
//!
//! It runs as long as somebody may come in, or another computer is saved
//! here, and goes on over an update of Moonship: what it begins for a stream
//! is the Moonship that is there by then. Only a newer one of its own kind
//! takes its place (`EDITION`).

use super::way::Way;
use crate::chat::js::J;
use crate::runtime::Runtime;
use crate::sys::Waits as _;
use crate::{apart, cli, sys, within};
use std::fs::{self, File};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::os::fd::AsRawFd;
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// Which `link/` this Moonship has: raised with every change of what is built
/// there, so that the one that runs gives way to it. A test sees to it.
pub const EDITION: u32 = 4;

const SOCKET: &str = "link.sock";

/// How long it has to answer what it knows by itself.
const ANSWERS: Duration = Duration::from_secs(3);

/// The most that is read of a line.
const LINE: usize = 256 << 10;

/// Its log is begun anew where it is longer.
const LOG: u64 = 1 << 20;

/// What it says of itself.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Standing {
    /// By which others find this computer.
    pub way: Way,
    pub edition: u32,
    pub port: u16,
    pub connected: Vec<Connected>,
    pid: Option<sys::Pid>,
}

/// A device that it has a connection to now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Connected {
    pub key: String,
    /// "192.0.2.7:47762", or "relay".
    pub by: String,
    /// How long a word takes there and back, in microseconds.
    pub trip: u64,
    pub streams: u64,
}

impl Standing {
    fn read(told: &J, pid: Option<sys::Pid>) -> Option<Self> {
        let connected = told.arr("connected").iter().filter_map(|one| {
            let word = |field: &str| one.str(field).unwrap_or_default().to_owned();
            let number = |field: &str| one.num(field).unwrap_or(0.).max(0.);
            Some(Connected { key: one.str("id")?.to_owned(), by: word("by"), trip: (number("rtt") * 1000.) as u64, streams: number("streams") as u64 })
        });
        let edition = told.str("version").and_then(|word| word.parse().ok()).unwrap_or(0);
        Some(Self { way: Way::read(told)?, edition, port: told.num("port")? as u16, connected: connected.collect(), pid })
    }

    /// Whether it is another login's than this one, which is at the screen: a
    /// Mac locks the keychain there, and what is begun there is of no use.
    fn of_another_login(&self) -> bool {
        self.pid.is_some_and(crate::login::another)
    }
}

/// Why no stream was opened.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    /// Nobody answers where that device was last found.
    Silent,
    /// It answers, and does not let this one in.
    Refused,
    /// Nothing is known of where it is.
    Nowhere,
    /// Nothing here could ask, or something else is wrong.
    Other,
}

fn beside() -> Option<PathBuf> {
    crate::beside::program("MOONSHIP_LINK_PROGRAM", "moonship-link")
}

/// The program, as this Moonship has it: none where this build has none.
pub fn program() -> Option<PathBuf> {
    beside().or_else(|| within::LINK.program())
}

/// Whether this Moonship has it, for whoever only asks.
pub fn there() -> bool {
    within::LINK.there() || beside().is_some()
}

fn connect(within: Duration) -> io::Result<UnixStream> {
    let helper = UnixStream::connect(Runtime::locate().dir.join(SOCKET))?;
    helper.reads_within(Some(within))?;
    helper.writes_within(Some(within))?;
    Ok(helper)
}

fn says(mut helper: &UnixStream, asked: &J) -> io::Result<()> {
    helper.write_all((asked.text() + "\n").as_bytes())
}

/// A line that nothing follows.
fn answered(asked: &J, within: Duration) -> io::Result<(J, Option<sys::Pid>)> {
    let helper = connect(within)?;
    says(&helper, asked)?;
    let mut line = String::new();
    BufReader::new((&helper).take(LINE as u64)).read_line(&mut line)?;
    Ok((J::parse(&line).ok_or(io::ErrorKind::InvalidData)?, sys::peer_pid(helper.as_raw_fd()).map(|pid| pid as sys::Pid)))
}

/// What the one that runs says of itself: none where none does.
pub fn who() -> Option<Standing> {
    let (told, pid) = answered(&J::obj().with("who", true), ANSWERS).ok()?;
    Standing::read(&told, pid)
}

/// Opens `channel` to the device that `way` leads to, with what is said there
/// first; `None` for `pack` leaves it to how far that device is. What is read
/// of it begins with that one's answer.
pub fn open(way: &Way, channel: u8, opening: &[u8], pack: Option<bool>, within: Duration) -> Result<UnixStream, Why> {
    let asked = J::obj().with("open", way.json()).with("channel", u64::from(channel)).with("opening", crate::network::me::hex(opening));
    let asked = match pack {
        Some(pack) => asked.with("pack", pack),
        None => asked,
    };
    let asked = asked.with("within", within.as_millis() as u64).with("answers", within.as_millis() as u64);
    let opened = || -> io::Result<(UnixStream, J)> {
        let helper = connect(2 * within + Duration::from_secs(1))?;
        says(&helper, &asked)?;
        // A byte at a time: what is behind the line is the stream's.
        let (mut line, mut byte) = (Vec::new(), [0]);
        loop {
            (&helper).read_exact(&mut byte)?;
            match byte[0] {
                b'\n' => break,
                _ if line.len() >= LINE => return Err(io::ErrorKind::InvalidData.into()),
                byte => line.push(byte),
            }
        }
        helper.reads_within(None)?;
        helper.writes_within(None)?;
        let told = J::parse(&String::from_utf8_lossy(&line)).ok_or(io::ErrorKind::InvalidData)?;
        Ok((helper, told))
    };
    let (stream, told) = opened().map_err(|_| Why::Other)?;
    match told.str("why") {
        None if told.flag("ok") => Ok(stream),
        Some("silent") => Err(Why::Silent),
        Some("refused") => Err(Why::Refused),
        Some("nowhere") => Err(Why::Nowhere),
        _ => Err(Why::Other),
    }
}

/// Waits beside the one that runs for so long, or until it ends: whether it
/// ran at all.
pub fn stays(within: Duration) -> bool {
    let Ok(helper) = connect(within) else { return false };
    let asked = J::obj().with("stay", true);
    let mut line = BufReader::new(&helper);
    if says(&helper, &asked).is_err() || line.read_line(&mut String::new()).unwrap_or(0) == 0 {
        return false;
    }
    let _ = line.read(&mut [0]);
    true
}

/// Has the one that runs end, and waits until it has: whoever is connected by
/// it comes back to the next one.
pub fn leave() {
    if answered(&J::obj().with("leave", true), ANSWERS).is_err() {
        return;
    }
    let until = Instant::now() + ANSWERS;
    while connect(ANSWERS).is_ok() && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// Sees to it that it runs, as this Moonship has it or newer: what it says of
/// itself, where it does within that time.
pub fn ensure(within: Duration) -> Option<Standing> {
    let until = Instant::now() + within;
    if let Some(standing) = who() {
        if standing.edition > EDITION || standing.edition == EDITION && !standing.of_another_login() {
            return Some(standing);
        }
        program()?;
        leave();
    }
    program()?;
    begin().inspect_err(|why| eprintln!("moonship: the link could not be begun: {why}")).ok()?;
    loop {
        if let Some(standing) = who() {
            return Some(standing);
        }
        if Instant::now() >= until {
            return None;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// Begins it apart from this process, which may be a window, or what sshd
/// began for a moment.
fn begin() -> io::Result<()> {
    let runtime = Runtime::locate();
    runtime.ensure_private()?;
    super::private(&super::folder()?)?;
    let log = runtime.dir.join("link.log");
    if fs::metadata(&log).is_ok_and(|told| told.len() > LOG) {
        let _ = fs::remove_file(&log);
    }
    let exe = crate::beside::own()?;
    let words = ["link", "keep"];
    if apart::begin(&runtime, exe, &words, &log) {
        return Ok(());
    }
    let errors = File::options().create(true).append(true).open(&log)?;
    let mut begun = cli::detached(Command::new(exe).args(words).stdin(Stdio::null()).stdout(Stdio::null()).stderr(errors))?;
    std::thread::Builder::new().name("link-keep".into()).spawn(move || drop(begun.wait())).map(drop)
}

/// `moonship link keep`: becomes that program, or has it below it for as long
/// as it lives. A Mac asks the person in the name of whoever answers for a
/// program before that reaches the network at home: here that is Moonship.
pub fn keep() -> Result<(), String> {
    apart::for_itself();
    let program = program().ok_or("This Moonship has no moonship-link.")?;
    let runtime = Runtime::locate();
    runtime.ensure_private().map_err(|e| e.to_string())?;
    let folder = super::folder().and_then(|folder| super::private(&folder).map(|()| folder)).map_err(|e| e.to_string())?;
    let own = crate::beside::own().map_err(|e| e.to_string())?;
    let mut command = Command::new(program);
    command.arg("run").arg(folder).arg(&runtime.dir).arg(own).arg(EDITION.to_string()).stdin(Stdio::null());
    for name in ["MOONSHIP_TERMINAL", apart::ITSELF, super::FROM_VAR, super::PEER_VAR] {
        command.env_remove(name);
    }
    becomes(command).map_err(|e| e.to_string())
}

#[cfg(target_os = "linux")]
fn becomes(mut command: Command) -> io::Result<()> {
    use std::os::unix::process::CommandExt;
    Err(command.exec())
}

#[cfg(target_os = "macos")]
fn becomes(mut command: Command) -> io::Result<()> {
    use std::os::unix::process::CommandExt;
    // Told to end, this process takes the program with it.
    sys::launcher_signals();
    let mut child = command.process_group(0).spawn()?;
    sys::provider_group(child.id() as sys::Pid);
    let ended = child.wait();
    sys::provider_group(0);
    ended.map(drop)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_the_program_says_of_itself_is_read_with_whom_it_is_connected() {
        let key = "a".repeat(64);
        let told = format!(
            r#"{{"id":"{key}","at":["192.0.2.7:47762"],"names":["studio.local:47762"],"relay":"","port":47762,"version":"3",
               "connected":[{{"id":"{key}","by":"192.0.2.9:47762","rtt":1.5,"ours":true,"streams":2}},{{"by":"relay"}}]}}"#
        );
        let standing = Standing::read(&J::parse(&told).unwrap(), None).unwrap();
        assert_eq!((standing.edition, standing.port, standing.way.key.as_str()), (3, 47762, key.as_str()));
        assert_eq!(standing.connected, [Connected { key, by: "192.0.2.9:47762".into(), trip: 1500, streams: 2 }]);
        assert_eq!(Standing::read(&J::parse(r#"{"failed":"x"}"#).unwrap(), None), None);
    }

    /// An update leaves the program that runs alone where it is the same one,
    /// so whoever changes it has to say so.
    #[test]
    fn the_edition_rises_with_whatever_is_built_of_the_program() {
        const BUILT: (u32, &str) = (EDITION, "e606f7977bd45191");
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../link");
        let (mut files, mut folders) = (vec![root.join("Cargo.toml"), root.join("Cargo.lock")], vec![root.join("src")]);
        while let Some(folder) = folders.pop() {
            for one in fs::read_dir(folder).unwrap().map(|one| one.unwrap().path()) {
                if one.is_dir() {
                    folders.push(one);
                } else if one.extension().is_some_and(|kind| kind == "rs") {
                    files.push(one);
                }
            }
        }
        files.sort();
        let all: Vec<u8> = files.iter().flat_map(|file| fs::read(file).unwrap_or_else(|why| panic!("{}: {why}", file.display()))).collect();
        let now = crate::network::me::hex(&sys::sha256(&all)[..8]);
        assert_eq!(BUILT.1, now, "link/ was changed: raise EDITION where a release has this one, and write {now:?} here");
    }
}
