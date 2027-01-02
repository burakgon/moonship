//! A link, and what a phone wants of another computer through this one, over
//! the road (`crate::road`): `moonship-link` has one connection to that
//! computer for all of them, which finds it wherever it is and goes over from
//! one network to the next. SSH is how two computers meet the first time, and
//! what is left where the road leads nowhere.
//!
//! The far end is begun as over SSH and says the same from its greeting on.
//! What comes before that is one message of each side: who connects and what
//! it judges, and what the other one is and how it is found from now on.
use super::known::{self, Trouble};
use super::profile::Host;
use super::worker::{HELLO, MAGIC};
use crate::chat::js::J;
use crate::network::message;
use crate::network::{me, picture::Kind};
use crate::road::{helper, way::Way};
use crate::sys::Waits as _;
use crate::update::Version;
use std::io::{self, Read};
use std::os::unix::net::UnixStream;
use std::time::Duration;

/// The channels of `crate::road::take` that a computer has.
const COMPUTER: u8 = 15;
pub(super) const SERVERS: u8 = 9;
pub(super) const FILES: u8 = 11;
pub(super) const DEVICES: u8 = 17;
/// `moonship-link` connects there by itself.
pub(super) const REACH: u8 = 14;

/// How long that computer has to be found, and once more to answer: where it
/// is there, both take less than a second.
const FINDS: Duration = Duration::from_millis(2500);

/// How long its Moonship has to begin: it may not run yet.
const BEGINS: Duration = Duration::from_secs(6);

const YES: u8 = 1;

/// Another computer whose Moonship has greeted over the road.
pub(super) struct Reached {
    /// All that it says from here on is the far end's, behind `hello`.
    pub stream: UnixStream,
    pub hello: [u8; HELLO],
    pub version: Option<Version>,
    about: Option<(&'static str, Kind)>,
    way: Option<Way>,
}

fn why(why: helper::Why) -> io::Error {
    match why {
        helper::Why::Refused => io::Error::new(io::ErrorKind::PermissionDenied, "it does not let this computer in this way"),
        helper::Why::Silent => io::Error::new(io::ErrorKind::TimedOut, "nobody answers this way"),
        helper::Why::Nowhere | helper::Why::Other => io::Error::other("there is no such way"),
    }
}

/// Opens one of these channels; what is read of it begins with the answer.
/// How far that computer is decides whether what it sends is packed.
pub(super) fn open(way: &Way, channel: u8, opening: &[u8]) -> io::Result<UnixStream> {
    if helper::who().is_none() {
        helper::ensure(FINDS).ok_or_else(|| why(helper::Why::Other))?;
    }
    helper::open(way, channel, opening, None, FINDS).map_err(why)
}

/// The one byte that comes first: whether that computer does it.
pub(super) fn answer(stream: &UnixStream, within: Duration) -> io::Result<u8> {
    let mut answer = [0];
    stream.reads_within(Some(within))?;
    (&mut &*stream).read_exact(&mut answer)?;
    stream.reads_within(None)?;
    Ok(answer[0])
}

pub(super) fn is_yes(answer: u8) -> bool {
    answer == YES
}

/// Has the far end of a link begun there, and reads up to its greeting.
pub(super) fn reach(way: &Way) -> io::Result<Reached> {
    let own = J::obj().with("name", me::name()).with("moonship", Version::current().to_string()).with("gates", u64::from(super::GATES));
    let mut opening = Vec::new();
    message::send(&mut opening, &own.text())?;
    let stream = open(way, COMPUTER, &opening)?;
    if !is_yes(answer(&stream, BEGINS)?) {
        return Err(why(helper::Why::Refused));
    }
    stream.reads_within(Some(BEGINS))?;
    let told = J::parse(&message::receive(&mut &stream)?).ok_or(io::ErrorKind::InvalidData)?;
    let mut hello = [0; HELLO];
    (&mut &stream).read_exact(&mut hello)?;
    stream.reads_within(None)?;
    if !hello.starts_with(MAGIC) {
        return Err(io::Error::other("it has no Terminals to show"));
    }
    let system = ["macOS", "Linux"].into_iter().find(|system| told.str("system") == Some(*system));
    Ok(Reached {
        stream,
        hello,
        version: told.str("moonship").and_then(Version::parse),
        about: system.zip(told.str("kind").and_then(Kind::read)),
        // It is the one that was asked, or none.
        way: told.get("link").and_then(Way::read).filter(|told| told.key == way.key),
    })
}

impl Reached {
    /// Keeps what it said of itself.
    pub fn is_known(&self, host: &Host) {
        if let Some(line) = self.about.and_then(|(system, kind)| me::line(system, kind)) {
            known::says(&host.name, &line);
        }
        if let Some(way) = &self.way {
            let _ = host.keep_way(way);
        }
    }
}

/// How the saved computer `host` is found, where it said so and something
/// here could go there.
pub(super) fn way(host: &Host) -> Option<Way> {
    host.way().filter(|_| helper::there())
}

impl From<helper::Why> for Trouble {
    fn from(why: helper::Why) -> Self {
        if why == helper::Why::Refused { Self::Refused } else { Self::Silent }
    }
}
