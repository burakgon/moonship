//! Calls to a server on this computer that speaks Connect over HTTP, as
//! Antigravity's does: JSON both ways, one answer to a call, and one after
//! another on a stream (connectrpc.com/docs/protocol). Each call has a
//! connection and a thread of its own, which waits; what came is read here.

use crate::chat::js::J;
use crate::sys::Waits as _;
use std::collections::HashMap;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, Shutdown, SocketAddr, TcpStream};
use std::os::fd::{AsRawFd, RawFd};
use std::os::unix::net::UnixStream;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};

/// The longest answer taken, and the longest of a stream's.
const LONGEST: usize = 64 << 20;
/// The longest line of an answer's head.
const LINE: u64 = 16 << 10;
/// How long the server may take to be there, and to answer a call.
const THERE: Duration = Duration::from_secs(1);
const ANSWERS: Duration = Duration::from_secs(20);

/// Where a server is heard, and what lets a call in.
#[derive(Debug, Clone)]
pub struct Place {
    pub port: u16,
    /// What goes before each method's name.
    pub service: &'static str,
    /// A header, and what it says.
    pub pass: (&'static str, String),
}

#[derive(Debug, PartialEq)]
pub enum Came {
    /// One of a stream's answers.
    Next(J),
    /// The answer to a call, or the end of a stream; else why it failed.
    Over(Result<J, Failed>),
}

/// Why a call failed.
#[derive(Debug, PartialEq, Eq)]
pub enum Failed {
    /// The server says no, and why.
    Refused(String),
    /// Nothing arrived there.
    Unreached,
    /// It went in between: what was asked may be done.
    Lost,
}

#[derive(Debug)]
pub struct Calls {
    place: Place,
    last: u64,
    tell: mpsc::Sender<(u64, Came)>,
    came: mpsc::Receiver<(u64, Came)>,
    /// A byte comes here with each, so that a poll wakes.
    woken: UnixStream,
    wake: Arc<UnixStream>,
    streams: HashMap<u64, TcpStream>,
    /// How many bytes were told.
    read: Arc<AtomicUsize>,
}

impl Calls {
    pub fn new(place: Place) -> io::Result<Calls> {
        let (tell, came) = mpsc::channel();
        let (woken, wake) = UnixStream::pair()?;
        woken.set_nonblocking(true)?;
        wake.set_nonblocking(true)?;
        Ok(Calls { place, last: 0, tell, came, woken, wake: Arc::new(wake), streams: HashMap::new(), read: Arc::default() })
    }

    /// Calls `method`: its answer comes with the number this gives.
    pub fn call(&mut self, method: &str, request: &J) -> u64 {
        self.begin(method, request, false)
    }

    /// Calls `method`, whose answers go on until `end`.
    pub fn stream(&mut self, method: &str, request: &J) -> u64 {
        self.begin(method, request, true)
    }

    /// Hears a stream no more.
    pub fn end(&mut self, stream: u64) {
        if let Some(server) = self.streams.remove(&stream) {
            let _ = server.shutdown(Shutdown::Both);
        }
    }

    pub fn fd(&self) -> RawFd {
        self.woken.as_raw_fd()
    }

    /// How many bytes the server told until now.
    pub fn read(&self) -> usize {
        self.read.load(Ordering::Relaxed)
    }

    /// What has come since, with the number of the call each is of.
    pub fn heard(&mut self) -> Vec<(u64, Came)> {
        let mut bytes = [0; 256];
        while self.woken.read(&mut bytes).is_ok_and(|n| n == bytes.len()) {}
        let came: Vec<(u64, Came)> = self.came.try_iter().collect();
        came.iter().for_each(|(id, came)| self.over(*id, came));
        came
    }

    /// Waits for what comes next, until `until`.
    pub fn wait(&mut self, until: Instant) -> Option<(u64, Came)> {
        let (id, came) = self.came.recv_timeout(until.saturating_duration_since(Instant::now())).ok()?;
        self.over(id, &came);
        Some((id, came))
    }

    /// A stream that ended is let go of: its connection stays open else.
    fn over(&mut self, id: u64, came: &Came) {
        if matches!(came, Came::Over(_)) {
            self.streams.remove(&id);
        }
    }

    fn begin(&mut self, method: &str, request: &J, streams: bool) -> u64 {
        self.last += 1;
        let (id, tell, wake, read) = (self.last, self.tell.clone(), self.wake.clone(), self.read.clone());
        let tell = move |came| {
            let heard = tell.send((id, came)).is_ok();
            let _ = (&*wake).write(&[0]);
            heard
        };
        let asked = self.asked(method, request, streams);
        let connected = TcpStream::connect_timeout(&SocketAddr::from((Ipv4Addr::LOCALHOST, self.place.port)), THERE).and_then(|server| Ok((server.try_clone()?, server)));
        let (held, server) = match connected {
            Ok(both) => both,
            Err(_) => {
                tell(Came::Over(Err(Failed::Unreached)));
                return id;
            }
        };
        if streams {
            self.streams.insert(id, held);
        }
        let spoke = std::thread::Builder::new().name("call".into()).spawn(move || {
            let over = spoken(server, &asked, streams, &read, |next| tell(Came::Next(next)));
            tell(Came::Over(over));
        });
        if spoke.is_err() {
            let _ = self.tell.send((id, Came::Over(Err(Failed::Unreached))));
            let _ = (&*self.wake).write(&[0]);
        }
        id
    }

    /// The whole request, as it goes to the server.
    fn asked(&self, method: &str, request: &J, streams: bool) -> Vec<u8> {
        let Place { port, service, pass: (pass, word) } = &self.place;
        let text = request.text();
        let (kind, size) = if streams { ("application/connect+json", text.len() + 5) } else { ("application/json", text.len()) };
        let mut asked = format!("POST /{service}/{method} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nContent-Type: {kind}\r\nConnect-Protocol-Version: 1\r\n{pass}: {word}\r\nContent-Length: {size}\r\nConnection: close\r\n\r\n").into_bytes();
        if streams {
            asked.push(0);
            asked.extend((text.len() as u32).to_be_bytes());
        }
        asked.extend(text.as_bytes());
        asked
    }
}

impl Drop for Calls {
    fn drop(&mut self) {
        // Their threads end with them.
        for server in self.streams.values() {
            let _ = server.shutdown(Shutdown::Both);
        }
    }
}

/// Why the server says no, without the number it wrote that down under.
fn refused(error: Option<J>) -> Failed {
    let error = error.unwrap_or_default();
    let why = error.str("message").or_else(|| error.str("code")).unwrap_or("It did not say why.");
    Failed::Refused(why.rsplit_once(" (error ID: ").map_or(why, |(why, _)| why).to_owned())
}

/// Asks, and hears the answer to the end; a stream's go to `next`, until
/// that wants no more.
fn spoken(mut server: TcpStream, asked: &[u8], streams: bool, read: &AtomicUsize, next: impl FnMut(J) -> bool) -> Result<J, Failed> {
    let ask = || -> io::Result<Body<TcpStream>> {
        server.set_nodelay(true)?;
        server.writes_within(Some(ANSWERS))?;
        server.reads_within(Some(ANSWERS))?;
        server.write_all(asked)?;
        let body = Body::open(server)?;
        // It may have nothing to tell for hours.
        if streams {
            body.from.get_ref().reads_within(None)?;
        }
        Ok(body)
    };
    ask().and_then(|body| told(body, streams, read, next)).unwrap_or(Err(Failed::Lost))
}

/// Reads an answer: the failure of the call is in it, that of reading
/// around it.
fn told(mut body: Body<impl Read>, streams: bool, read: &AtomicUsize, mut next: impl FnMut(J) -> bool) -> io::Result<Result<J, Failed>> {
    let parsed = |bytes: &[u8]| {
        read.fetch_add(bytes.len(), Ordering::Relaxed);
        std::str::from_utf8(bytes).ok().and_then(J::parse_agent)
    };
    if body.status != 200 || !streams {
        let mut bytes = Vec::new();
        (&mut body).take(LONGEST as u64).read_to_end(&mut bytes)?;
        return Ok(match (body.status, parsed(&bytes)) {
            (200, Some(answer)) => Ok(answer),
            (_, error) => Err(refused(error)),
        });
    }
    loop {
        let mut head = [0; 5];
        body.read_exact(&mut head)?;
        let size = u32::from_be_bytes([head[1], head[2], head[3], head[4]]) as usize;
        // Pressed together is what nobody asked for.
        if head[0] & 1 != 0 || size > LONGEST {
            return Err(io::Error::other("what it tells cannot be read"));
        }
        let mut bytes = vec![0; size];
        body.read_exact(&mut bytes)?;
        let answer = parsed(&bytes).unwrap_or_default();
        if head[0] & 2 != 0 {
            return Ok(answer.get("error").map_or(Ok(J::Null), |error| Err(refused(Some(error.clone())))));
        }
        if !next(answer) {
            return Ok(Ok(J::Null));
        }
    }
}

/// What an HTTP/1.1 answer holds after its head.
struct Body<R> {
    from: BufReader<R>,
    status: u32,
    left: Left,
}

enum Left {
    /// So many bytes, with nothing after them.
    Bytes(u64),
    /// So many of a chunk; then comes the next, unless this is none yet.
    Chunk(u64, bool),
    /// All there is until it closes.
    All,
}

impl<R: Read> Body<R> {
    fn open(from: R) -> io::Result<Body<R>> {
        let mut body = Body { from: BufReader::new(from), status: 0, left: Left::All };
        body.status = body.line()?.split(' ').nth(1).and_then(|status| status.parse().ok()).ok_or_else(|| io::Error::other("no HTTP"))?;
        loop {
            let line = body.line()?;
            let Some((name, value)) = line.split_once(':') else { break };
            let value = value.trim();
            if name.eq_ignore_ascii_case("transfer-encoding") && value.eq_ignore_ascii_case("chunked") {
                body.left = Left::Chunk(0, false);
            } else if name.eq_ignore_ascii_case("content-length") && !matches!(body.left, Left::Chunk(..)) {
                body.left = Left::Bytes(value.parse().map_err(io::Error::other)?);
            }
        }
        Ok(body)
    }

    /// A line, without its end.
    fn line(&mut self) -> io::Result<String> {
        let mut line = String::new();
        (&mut self.from).take(LINE).read_line(&mut line)?;
        match line.strip_suffix('\n') {
            Some(line) => Ok(line.trim_end_matches('\r').to_owned()),
            None => Err(io::ErrorKind::UnexpectedEof.into()),
        }
    }
}

impl<R: Read> Read for Body<R> {
    fn read(&mut self, into: &mut [u8]) -> io::Result<usize> {
        if let Left::Chunk(0, more) = self.left {
            // The last one's bytes end with an empty line.
            if more {
                self.line()?;
            }
            let size = self.line()?;
            let size = u64::from_str_radix(size.split(';').next().unwrap_or_default().trim(), 16).map_err(io::Error::other)?;
            self.left = if size == 0 { Left::Bytes(0) } else { Left::Chunk(size, true) };
        }
        let (Left::Bytes(left) | Left::Chunk(left, _)) = &mut self.left else { return self.from.read(into) };
        let most = into.len().min(usize::try_from(*left).unwrap_or(usize::MAX));
        if most == 0 {
            return Ok(0);
        }
        let read = self.from.read(&mut into[..most])?;
        *left -= read as u64;
        // It closed in the middle of what it promised.
        if read == 0 { Err(io::ErrorKind::UnexpectedEof.into()) } else { Ok(read) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    fn body(answer: &str) -> Vec<u8> {
        answer.replace('\n', "\r\n").into_bytes()
    }

    fn enveloped(flag: u8, text: &str) -> Vec<u8> {
        let mut bytes = vec![flag];
        bytes.extend((text.len() as u32).to_be_bytes());
        bytes.extend(text.as_bytes());
        bytes
    }

    /// The bytes as a server's chunks of `size`.
    fn chunked(bytes: &[u8], size: usize) -> Vec<u8> {
        let mut all = body("HTTP/1.1 200 OK\nContent-Type: application/connect+json\nTransfer-Encoding: chunked\n\n");
        for chunk in bytes.chunks(size) {
            all.extend(format!("{:x}\r\n", chunk.len()).as_bytes());
            all.extend(chunk);
            all.extend(b"\r\n");
        }
        all.extend(b"0\r\n\r\n");
        all
    }

    #[test]
    fn a_stream_s_answers_come_whole_however_they_are_cut_into_chunks() {
        let long = "ğ".repeat(40_000);
        let mut sent = enveloped(0, r#"{"n":1}"#);
        sent.extend(enveloped(0, &format!(r#"{{"text":"{long}"}}"#)));
        sent.extend(enveloped(2, "{}"));
        for size in [1, 3, 4096, usize::MAX >> 1] {
            let mut came = Vec::new();
            let bytes = chunked(&sent, size.min(sent.len()));
            let read = AtomicUsize::new(0);
            let over = told(Body::open(&bytes[..]).unwrap(), true, &read, |next| {
                came.push(next);
                true
            });
            assert_eq!((over.unwrap(), read.into_inner()), (Ok(J::Null), sent.len() - 15));
            assert_eq!((came.len(), came[0].num("n"), came[1].str("text")), (2, Some(1.0), Some(&*long)), "in chunks of {size}");
        }
        // It ends with why it failed, or in the middle.
        let failed = chunked(&enveloped(2, r#"{"error":{"code":"not_found","message":"no such conversation (error ID: 96f8)"}}"#), 7);
        let over = |bytes: &[u8]| told(Body::open(bytes).unwrap(), true, &AtomicUsize::new(0), |_| true);
        assert_eq!(over(&failed).unwrap(), Err(Failed::Refused("no such conversation".into())));
        let cut = chunked(&sent, 64);
        assert!(over(&cut[..cut.len() / 2]).is_err());
    }

    #[test]
    fn a_call_is_heard_with_its_number_and_a_stream_until_it_is_ended() {
        let server = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let place = Place { port: server.local_addr().unwrap().port(), service: "a.Service", pass: ("x-pass", "word".into()) };
        let serve = std::thread::spawn(move || {
            let read = |from: &mut BufReader<TcpStream>| {
                let (mut head, mut size) = (String::new(), 0);
                loop {
                    let at = head.len();
                    from.read_line(&mut head).unwrap();
                    let line = head[at..].to_ascii_lowercase();
                    size = line.strip_prefix("content-length: ").map_or(size, |n| n.trim().parse().unwrap());
                    if line == "\r\n" {
                        break;
                    }
                }
                let mut body = vec![0; size];
                from.read_exact(&mut body).unwrap();
                (head, body)
            };
            let mut one = BufReader::new(server.accept().unwrap().0);
            let (head, asked) = read(&mut one);
            assert!(head.starts_with("POST /a.Service/Say HTTP/1.1\r\n") && head.contains("\r\nx-pass: word\r\n"), "{head}");
            assert_eq!(asked, br#"{"words":"hello"}"#);
            one.get_mut().write_all(&body("HTTP/1.1 200 OK\ncontent-length: 12\n\n")).unwrap();
            one.get_mut().write_all(br#"{"took":"y"}"#).unwrap();
            let mut two = BufReader::new(server.accept().unwrap().0);
            read(&mut two);
            two.get_mut().write_all(&body("HTTP/1.1 500 Internal Server Error\nContent-Length: 51\n\n")).unwrap();
            two.get_mut().write_all(br#"{"code":"unknown","message":"no (error ID: 9668)" }"#).unwrap();
            let mut three = BufReader::new(server.accept().unwrap().0);
            assert_eq!(read(&mut three).1, enveloped(0, "{}"));
            let first = chunked(&enveloped(0, r#"{"n":1}"#), 512);
            three.get_mut().write_all(&first[..first.len() - 5]).unwrap();
            // Nothing more comes; the client's end is heard.
            assert_eq!(three.read(&mut [0; 8]).unwrap_or(0), 0);
            let mut ended = BufReader::new(server.accept().unwrap().0);
            read(&mut ended);
            ended.get_mut().write_all(&chunked(&enveloped(2, "{}"), 512)).unwrap();
        });
        let mut calls = Calls::new(place).unwrap();
        let until = crate::patience::patience();
        let one = calls.call("Say", &J::obj().with("words", "hello"));
        assert_eq!(calls.wait(until), Some((one, Came::Over(Ok(J::obj().with("took", "y"))))));
        let two = calls.call("Say", &J::obj());
        assert_eq!(calls.wait(until), Some((two, Came::Over(Err(Failed::Refused("no".into()))))));
        let three = calls.stream("Go", &J::obj());
        assert_eq!(calls.wait(until), Some((three, Came::Next(J::obj().with("n", 1u64)))));
        assert!(calls.heard().is_empty());
        calls.end(three);
        assert_eq!(calls.wait(until), Some((three, Came::Over(Err(Failed::Lost)))));
        // One the server ends is let go of, too.
        let ended = calls.stream("Go", &J::obj());
        assert_eq!(calls.wait(until), Some((ended, Came::Over(Ok(J::Null)))));
        assert!(calls.streams.is_empty());
        serve.join().unwrap();
        // Nobody is there any more; a program another test starts just now
        // may hold the place a moment longer.
        let four = calls.call("Say", &J::obj());
        assert!(matches!(calls.wait(until), Some((id, Came::Over(Err(Failed::Unreached | Failed::Lost)))) if id == four));
    }
}
