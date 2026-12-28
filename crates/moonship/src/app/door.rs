//! The way out for the pages of another computer's browser. The Chromium of
//! this window draws them, but all they load goes out from that computer:
//! `localhost` is its own there, and nothing of this computer or its network
//! is theirs (ADR-0073). Chromium takes a SOCKS proxy for them, which is a
//! door of this App's, one for each of those computers. The kernel says who
//! connects, and no program but our own Chromium gets through.
//!
//! The pages agents draw into their answers go out by one too, of their own
//! (`webs.rs`): it leads to the few places those may take a script or a font
//! from, and to no other place of the web nor to this computer.
use super::connection::Connection;
use super::forwards::{Lease, Listener};
use crate::bridge::preview::{self, Unreached};
use crate::chat::visuals;
use crate::sys;
use std::io::{self, Read, Write};
use std::net::{Ipv4Addr, Ipv6Addr, Shutdown, TcpStream, ToSocketAddrs};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

/// More than Chromium has at once through one proxy.
const MOST: usize = 128;
/// How long what a page asks for waits for its computer to be back: a line
/// that is made anew within that is not noticed.
const WAITS: Duration = Duration::from_secs(20);
const AGAIN: Duration = Duration::from_millis(250);
/// The one process of Chromium's that has to do with the network.
const NETWORK: &str = "--utility-sub-type=network.mojom.NetworkService";

type Way = Arc<Mutex<Connection>>;

pub(super) struct Door {
    listener: Listener,
    way: Way,
}

impl Door {
    pub fn open(to: Connection) -> io::Result<Self> {
        Self::for_whom(to, lets)
    }

    fn for_whom(to: Connection, may: impl Fn(u16, u16) -> bool + Send + Sync + 'static) -> io::Result<Self> {
        let way: Way = Arc::new(Mutex::new(to));
        let leads = way.clone();
        let listener = Listener::bind((Ipv4Addr::LOCALHOST, 0).into(), MOST, None, move |client, lease| {
            let [from, at] = [client.peer_addr(), client.local_addr()].map(|end| end.map_or(0, |end| end.port()));
            if may(from, at) {
                let _ = lead(client, lease, &leads);
            }
        })?;
        Ok(Self { listener, way })
    }

    pub fn port(&self) -> u16 {
        self.listener.port()
    }

    /// The way to its computer is this one from now on.
    pub fn leads(&self, to: &Connection) {
        let mut way = self.way.lock().unwrap_or_else(PoisonError::into_inner);
        if !way.same(to) {
            *way = to.clone();
        }
    }
}

/// Whether the connection from port `from` to port `at` of this computer is our
/// own Chromium's.
pub(super) fn lets(from: u16, at: u16) -> bool {
    sys::connects(from, at, is_our_browser).is_some()
}

/// Whether process `pid` is what our own Chromium connects with.
fn is_our_browser(pid: sys::Pid) -> bool {
    sys::process(pid).is_some_and(|process| process.parent == std::process::id() as sys::Pid) && is_network(&sys::arguments(pid))
}

/// Whether a process that has these words is that one. On Linux Chromium
/// writes them anew as one text, for who looks at it with `ps`.
fn is_network(words: &[String]) -> bool {
    match words {
        [text] if cfg!(target_os = "linux") => text.split(' ').any(|word| word == NETWORK),
        words => words.iter().any(|word| word == NETWORK),
    }
}

/// Asks the computer there to connect as the page wants, and carries both
/// ways from then on.
fn lead(mut client: TcpStream, lease: &Lease, way: &Way) -> io::Result<()> {
    client.set_read_timeout(Some(Duration::from_secs(10)))?;
    client.set_write_timeout(Some(Duration::from_secs(10)))?;
    let (host, port) = asked(&mut client)?;
    let until = Instant::now() + WAITS;
    let reached = loop {
        let to = way.lock().unwrap_or_else(PoisonError::into_inner).clone();
        let reached = match to.stream(false) {
            Ok(stream) => preview::reach(stream, &host, port),
            Err(_) => Err(Unreached::Away),
        };
        // One of a computer that was removed is not coming back.
        if reached.as_ref().err() != Some(&Unreached::Away) || Instant::now() >= until || lease.over() {
            break reached;
        }
        std::thread::sleep(AGAIN);
    };
    // How SOCKS says it: done, no such place, nothing there, or nobody asked.
    let word = match &reached {
        Ok(_) => 0,
        Err(Unreached::NoHost) => 4,
        Err(Unreached::Refused) => 5,
        Err(Unreached::Away) => 3,
    };
    client.write_all(&[5, word, 0, 1, 0, 0, 0, 0, 0, 0])?;
    client.set_read_timeout(None)?;
    preview::relay(client, reached.map_err(|_| io::ErrorKind::ConnectionRefused)?, preview::HOLDS)
}

/// The one way out for the pages agents drew. Whoever finds its port gets
/// nowhere by it that they do not get to by themselves.
pub(super) fn for_drawn() -> io::Result<Listener> {
    Listener::bind((Ipv4Addr::LOCALHOST, 0).into(), MOST, None, |client, _| {
        let _ = let_out(client, |host, port| visuals::is_place(host) && port == 443);
    })
}

/// Connects a page to the place it asks for, where it `may` go there, and
/// carries both ways from then on.
fn let_out(mut client: TcpStream, may: impl Fn(&str, u16) -> bool) -> io::Result<()> {
    client.set_read_timeout(Some(Duration::from_secs(10)))?;
    client.set_write_timeout(Some(Duration::from_secs(10)))?;
    let (host, port) = asked(&mut client)?;
    let place = if may(&host, port) { reach(&host, port).map_err(|_| 4) } else { Err(2) };
    // How SOCKS says it: done, not allowed, or no such place.
    client.write_all(&[5, place.as_ref().err().copied().unwrap_or(0), 0, 1, 0, 0, 0, 0, 0, 0])?;
    let Ok(place) = place else { return Ok(()) };
    client.set_read_timeout(None)?;
    client.set_write_timeout(None)?;
    let (from, to) = (place.try_clone()?, client.try_clone()?);
    let back = std::thread::Builder::new().name("page-door".into()).spawn(move || carry(from, to))?;
    carry(client, place);
    let _ = back.join();
    Ok(())
}

/// The first address of `host` that answers.
fn reach(host: &str, port: u16) -> io::Result<TcpStream> {
    let mut last = io::ErrorKind::NotFound.into();
    for address in (host, port).to_socket_addrs()? {
        match TcpStream::connect_timeout(&address, Duration::from_secs(10)) {
            Ok(there) => return Ok(there),
            Err(why) => last = why,
        }
    }
    Err(last)
}

/// Carries all that `from` says to `to`, which hears that it was all.
fn carry(mut from: TcpStream, mut to: TcpStream) {
    let _ = io::copy(&mut from, &mut to);
    let _ = to.shutdown(Shutdown::Write);
}

/// How Chromium greets a proxy that asks for no password: the kernel said who
/// it is. WebKit greets one so too.
const GREETS: [u8; 3] = [5, 1, 0];

/// Whereto a program wants, in the words of SOCKS 5 (RFC 1928): a name is
/// looked up by the computer it is for.
fn asked(client: &mut (impl Read + Write)) -> io::Result<(String, u16)> {
    // The same Chromium connects for every other page too. What one of those
    // sends here, by a fetch or a call, begins in another way.
    let mut hello = [0; 3];
    client.read_exact(&mut hello)?;
    if hello != GREETS {
        return Err(io::ErrorKind::InvalidData.into());
    }
    client.write_all(&[5, 0])?;
    let mut wants = [0; 4];
    client.read_exact(&mut wants)?;
    let host = match wants {
        [5, 1, _, 1] => {
            let mut address = [0; 4];
            client.read_exact(&mut address)?;
            Ipv4Addr::from(address).to_string()
        }
        [5, 1, _, 4] => {
            let mut address = [0; 16];
            client.read_exact(&mut address)?;
            Ipv6Addr::from(address).to_string()
        }
        [5, 1, _, 3] => {
            let mut length = [0];
            client.read_exact(&mut length)?;
            let mut name = vec![0; usize::from(length[0])];
            client.read_exact(&mut name)?;
            let name = String::from_utf8(name).map_err(|_| io::ErrorKind::InvalidData)?;
            name.trim_start_matches('[').trim_end_matches(']').to_owned()
        }
        // Nothing but a connection out.
        _ => {
            client.write_all(&[5, 7, 0, 1, 0, 0, 0, 0, 0, 0])?;
            return Err(io::ErrorKind::Unsupported.into());
        }
    };
    let mut port = [0; 2];
    client.read_exact(&mut port)?;
    Ok((host, u16::from_be_bytes(port)))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What is said to it, and what it answers.
    struct Talk<'a>(&'a [u8], Vec<u8>);
    impl Read for Talk<'_> {
        fn read(&mut self, into: &mut [u8]) -> io::Result<usize> {
            self.0.read(into)
        }
    }
    impl Write for Talk<'_> {
        fn write(&mut self, from: &[u8]) -> io::Result<usize> {
            self.1.write(from)
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn a_page_says_whereto_by_name_or_by_address() {
        let wants = |what: &[u8]| {
            let said = [&[5, 1, 0], what].concat();
            let mut talk = Talk(&said, Vec::new());
            (asked(&mut talk).ok(), talk.1)
        };
        let name = |name: &str| [&[5, 1, 0, 3, name.len() as u8], name.as_bytes(), &[0x0b, 0xb8]].concat();
        assert_eq!(wants(&name("localhost")), (Some(("localhost".into(), 3000)), vec![5, 0]));
        assert_eq!(wants(&name("[::1]")).0, Some(("::1".into(), 3000)));
        assert_eq!(wants(&[5, 1, 0, 1, 10, 0, 0, 7, 0, 80]).0, Some(("10.0.0.7".into(), 80)));
        let newer = [&[5, 1, 0, 4][..], &[0; 15], &[1, 1, 187]].concat();
        assert_eq!(wants(&newer).0, Some(("::1".into(), 443)));
        // Neither to listen there, nor what is no address.
        assert_eq!(wants(&[5, 2, 0, 1, 10, 0, 0, 7, 0, 80]), (None, vec![5, 0, 5, 7, 0, 1, 0, 0, 0, 0, 0, 0]));
        assert_eq!(wants(&[5, 1, 0, 3, 2, 0xff, 0xfe, 0, 80]).0, None);
        // One that knows only a name and a password, another SOCKS, and what
        // a page of the person's sends that found the port: a fetch, and a
        // call's first word, whose length stands before it.
        for hello in [&[5, 1, 2][..], &[4, 1, 0, 80, 127, 0, 0, 1, 0], b"GET / HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n", &[0, 100, 0, 1, 0, 80, 0x21, 0x12, 0xa4, 0x42]] {
            let mut talk = Talk(hello, Vec::new());
            assert!(asked(&mut talk).is_err() && talk.1.is_empty());
        }
    }

    /// Asks the door at `port` for a place: what it answers, and the way
    /// there.
    fn wanted(port: u16, host: &str, at: u16) -> (u8, TcpStream) {
        let mut client = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).unwrap();
        client.set_read_timeout(Some(crate::patience::PATIENCE)).unwrap();
        let name = [&[5, 1, 0, 5, 1, 0, 3, host.len() as u8], host.as_bytes(), &at.to_be_bytes()[..]].concat();
        client.write_all(&name).unwrap();
        let mut said = [0; 12];
        client.read_exact(&mut said).unwrap();
        assert_eq!((&said[..3], &said[4..]), (&[5, 0, 5][..], &[0, 1, 0, 0, 0, 0, 0, 0][..]));
        (said[3], client)
    }

    /// A page an agent drew gets to the places that keep scripts and fonts for
    /// everybody, and to no other: none of the web, none of this computer.
    #[test]
    fn a_page_an_agent_drew_gets_to_no_place_but_the_known_ones() {
        let server = std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let at = server.local_addr().unwrap().port();
        let door = for_drawn().unwrap();
        for (host, port) in [("localhost", at), ("127.0.0.1", at), ("orbit.example", 443), ("cdn.jsdelivr.net", 80), ("cdn.jsdelivr.net.orbit.example", 443)] {
            assert_eq!(wanted(door.port(), host, port).0, 2, "{host}");
        }
        server.set_nonblocking(true).unwrap();
        assert_eq!(server.accept().map(|_| ()).unwrap_err().kind(), io::ErrorKind::WouldBlock);
        // Where it may go, both say all they have to say.
        server.set_nonblocking(false).unwrap();
        let open = Listener::bind((Ipv4Addr::LOCALHOST, 0).into(), 4, None, |client, _| {
            let _ = let_out(client, |host, _| host == "127.0.0.1");
        });
        let open = open.unwrap();
        let (said, mut client) = wanted(open.port(), "127.0.0.1", at);
        assert_eq!(said, 0);
        let (mut there, _) = server.accept().unwrap();
        there.set_read_timeout(Some(crate::patience::PATIENCE)).unwrap();
        client.write_all(b"which font?").unwrap();
        client.shutdown(Shutdown::Write).unwrap();
        let mut heard = String::new();
        there.read_to_string(&mut heard).unwrap();
        there.write_all(b"this one").unwrap();
        drop(there);
        let mut answer = String::new();
        client.read_to_string(&mut answer).unwrap();
        assert_eq!((heard.as_str(), answer.as_str()), ("which font?", "this one"));
        // A place where nobody answers is told as one that is not there.
        drop(server);
        assert_eq!(wanted(open.port(), "127.0.0.1", at).0, 4);
    }

    #[test]
    fn our_browser_is_known_by_the_words_of_its_process() {
        let words = |words: &[&str]| is_network(&words.iter().map(|&word| word.to_owned()).collect::<Vec<_>>());
        let helper = "/opt/moonship/lib/moonship/moonship-helper";
        assert!(words(&[helper, "--type=utility", NETWORK, "--lang=en-US"]));
        assert_eq!(words(&[&format!("{helper} --type=utility {NETWORK} --lang=en-US ")]), cfg!(target_os = "linux"));
        // Another of its processes, and a program that only speaks of it.
        assert!(!words(&[helper, "--type=utility", "--utility-sub-type=storage.mojom.StorageService"]));
        assert!(!words(&[&format!("{helper} --type=renderer --lang=en-US")]));
        assert!(!words(&["git", "commit", "-m", &format!("Start with {NETWORK} once")]) && !words(&[]));
    }

    /// A program that is not our browser hears nothing, and one that is has
    /// to do without a computer that is gone.
    #[test]
    fn nobody_but_our_browser_gets_through() {
        let knock = |door: &Door| {
            let mut client = TcpStream::connect((Ipv4Addr::LOCALHOST, door.port())).unwrap();
            client.set_read_timeout(Some(crate::patience::PATIENCE)).unwrap();
            let _ = client.write_all(&[5, 1, 0, 5, 1, 0, 3, 9, b'l', b'o', b'c', b'a', b'l', b'h', b'o', b's', b't', 0, 80]);
            let mut said = Vec::new();
            let _ = client.read_to_end(&mut said);
            said
        };
        let gone = Connection::new(Some(crate::bridge::Destination::other("studio")), false);
        // This test is not Chromium, though it is this very program.
        assert_eq!(knock(&Door::open(gone.clone()).unwrap()), []);
        let mut open = Door::for_whom(gone, |_, _| true).unwrap();
        let mut client = TcpStream::connect((Ipv4Addr::LOCALHOST, open.port())).unwrap();
        client.write_all(&[5, 1, 0]).unwrap();
        let mut said = [0; 2];
        client.read_exact(&mut said).unwrap();
        assert_eq!(said, [5, 0]);
        // It closes all it had with it.
        open.leads(&Connection::new(None, false));
        drop(std::mem::replace(&mut open, Door::for_whom(Connection::new(None, false), |_, _| true).unwrap()));
        assert_eq!(client.read(&mut said).unwrap_or(0), 0);
    }
}
