//! A WebSocket on a Unix socket of this computer, as Codex's shared server
//! speaks it: text messages, whole, both ways (RFC 6455, the client's part).

use crate::sys;
use crate::sys::Waits as _;
use std::io::{self, Read, Write};
use std::os::fd::{AsRawFd, RawFd};
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::sync::mpsc;
use std::time::Duration;

/// The longest message taken: what is longer ends the connection.
const MESSAGE_MAX: usize = 64 << 20;
/// How much is read at one wake: then the clients and the timers have their
/// turn.
const READ_MAX: usize = 256 << 10;
/// How long the server may take to say hello.
const HELLO: Duration = Duration::from_secs(2);

#[derive(Debug)]
pub struct Socket {
    stream: UnixStream,
    /// What is said goes out on a thread of its own: a server that does not
    /// read for a moment holds nothing up here.
    out: mpsc::Sender<Vec<u8>>,
    /// Bytes read that are no whole frame yet, and a message's parts so far.
    raw: Vec<u8>,
    message: Vec<u8>,
    gone: bool,
}

impl Socket {
    /// Connects to the server at `path`.
    pub fn connect(path: &Path) -> io::Result<Socket> {
        let mut stream = UnixStream::connect(path)?;
        stream.reads_within(Some(HELLO))?;
        let mut key = [0u8; 16];
        sys::random(&mut key)?;
        let key = crate::resume::encoded(&key);
        stream.write_all(format!("GET / HTTP/1.1\r\nHost: localhost\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: {key}\r\nSec-WebSocket-Version: 13\r\n\r\n").as_bytes())?;
        let (mut raw, mut chunk) = (Vec::new(), [0u8; 4096]);
        let end = loop {
            if let Some(at) = raw.windows(4).position(|four| four == b"\r\n\r\n") {
                break at + 4;
            }
            let n = match stream.read(&mut chunk) {
                // A signal woke it, which says nothing of the server: the
                // greeting is still to come.
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                read => read?,
            };
            if n == 0 || raw.len() > 16 << 10 {
                return Err(io::Error::other("the server did not answer"));
            }
            raw.extend(&chunk[..n]);
        };
        if !raw.starts_with(b"HTTP/1.1 101 ") {
            return Err(io::Error::other("the server takes no WebSocket"));
        }
        raw.drain(..end);
        // Read only once there is something to: a wake for nothing waits a
        // moment, not for ever.
        stream.reads_within(Some(Duration::from_millis(50)))?;
        let (out, given) = mpsc::channel::<Vec<u8>>();
        let mut writer = stream.try_clone()?;
        std::thread::Builder::new().name("socket-out".into()).spawn(move || {
            for frame in given {
                if writer.write_all(&frame).is_err() {
                    let _ = writer.shutdown(std::net::Shutdown::Both);
                    return;
                }
            }
        })?;
        Ok(Socket { stream, out, raw, message: Vec::new(), gone: false })
    }

    pub fn fd(&self) -> RawFd {
        self.stream.as_raw_fd()
    }

    /// Says a message; false once the server is gone.
    pub fn say(&self, text: &str) -> bool {
        !self.gone && self.out.send(framed(1, text.as_bytes())).is_ok()
    }

    /// Whether the server is gone.
    pub fn gone(&self) -> bool {
        self.gone
    }

    /// The messages that came since: called once the socket can be read.
    pub fn read(&mut self) -> Vec<String> {
        let mut chunk = vec![0u8; READ_MAX];
        match self.stream.read(&mut chunk) {
            Ok(0) => self.gone = true,
            Ok(n) => self.raw.extend(&chunk[..n]),
            Err(e) if matches!(e.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut | io::ErrorKind::Interrupted) => {}
            Err(_) => self.gone = true,
        }
        self.whole()
    }

    /// How much it holds that is no whole message yet, in bytes.
    pub fn held(&self) -> usize {
        self.raw.len() + self.message.len()
    }

    /// The messages that are whole in what was read.
    pub fn whole(&mut self) -> Vec<String> {
        let mut messages = Vec::new();
        let mut at = 0;
        while let Some((kind, last, body, next)) = frame(&self.raw[at..]) {
            let body = &self.raw[at + body..at + next];
            match kind {
                0..=2 => {
                    self.message.extend(body);
                    if last {
                        messages.extend(String::from_utf8(std::mem::take(&mut self.message)).ok());
                    }
                }
                8 => self.gone = true,
                9 => {
                    let _ = self.out.send(framed(10, body));
                }
                _ => {}
            }
            at += next;
        }
        self.raw.drain(..at);
        if self.raw.len().max(self.message.len()) > MESSAGE_MAX {
            self.gone = true;
        }
        messages
    }
}

/// The frame at the start of `raw`: its kind, whether it ends a message,
/// where its body begins and where it ends; None while it is not all there.
/// A server's frames are not masked.
fn frame(raw: &[u8]) -> Option<(u8, bool, usize, usize)> {
    let (&head, &size) = (raw.first()?, raw.get(1)?);
    let (begins, size) = match size & 0x7f {
        126 => (4, u64::from(u16::from_be_bytes(raw.get(2..4)?.try_into().ok()?))),
        127 => (10, u64::from_be_bytes(raw.get(2..10)?.try_into().ok()?)),
        size => (2, u64::from(size)),
    };
    let ends = begins + usize::try_from(size).ok()?;
    (raw.len() >= ends).then_some((head & 0x0f, head & 0x80 != 0, begins, ends))
}

/// A client's frame: whole, and masked, as the protocol wants it of one.
fn framed(kind: u8, body: &[u8]) -> Vec<u8> {
    let mut mask = [0u8; 4];
    let _ = sys::random(&mut mask);
    let mut out = Vec::with_capacity(body.len() + 14);
    out.push(0x80 | kind);
    match body.len() {
        n @ 0..126 => out.push(0x80 | n as u8),
        n @ 126..65536 => {
            out.push(0x80 | 126);
            out.extend((n as u16).to_be_bytes());
        }
        n => {
            out.push(0x80 | 127);
            out.extend((n as u64).to_be_bytes());
        }
    }
    out.extend(mask);
    out.extend(body.iter().enumerate().map(|(at, byte)| byte ^ mask[at % 4]));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pair() -> (Socket, UnixStream) {
        let (ours, theirs) = UnixStream::pair().unwrap();
        ours.reads_within(Some(Duration::from_millis(20))).unwrap();
        let (out, given) = mpsc::channel::<Vec<u8>>();
        let mut writer = ours.try_clone().unwrap();
        std::thread::spawn(move || given.iter().for_each(|frame| writer.write_all(&frame).unwrap()));
        (Socket { stream: ours, out, raw: Vec::new(), message: Vec::new(), gone: false }, theirs)
    }

    fn plain(kind: u8, last: bool, body: &[u8]) -> Vec<u8> {
        let mut out = vec![kind | if last { 0x80 } else { 0 }];
        match body.len() {
            n @ 0..126 => out.push(n as u8),
            n @ 126..65536 => {
                out.push(126);
                out.extend((n as u16).to_be_bytes());
            }
            n => {
                out.push(127);
                out.extend((n as u64).to_be_bytes());
            }
        }
        out.extend(body);
        out
    }

    #[test]
    fn messages_come_whole_however_they_are_cut_and_however_long_they_are() {
        let long = "ğ".repeat(90_000);
        let mut sent = plain(1, true, b"one");
        sent.extend(plain(1, false, b"in "));
        // A ping may stand between a message's parts.
        sent.extend(plain(9, true, b"there?"));
        sent.extend(plain(0, false, b"three "));
        sent.extend(plain(0, true, b"parts"));
        sent.extend(plain(1, true, "a".repeat(300).as_bytes()));
        sent.extend(plain(1, true, long.as_bytes()));
        for cut in [1, 2, 3, 7, 1000, 1 << 20] {
            let (mut socket, mut theirs) = pair();
            let mut got = Vec::new();
            // Byte by byte where the frames' heads are, coarser after, and
            // never more at once than a socket holds unread.
            let (heads, rest) = sent.split_at(400);
            for piece in heads.chunks(cut).chain(rest.chunks(4000)) {
                theirs.write_all(piece).unwrap();
                got.extend(socket.read());
            }
            while got.len() < 4 {
                got.extend(socket.read());
            }
            assert_eq!(got, ["one", "in three parts", &"a".repeat(300), &long], "{cut}");
            assert!(!socket.gone());
            // It answered the ping with its words, masked.
            let mut pong = [0u8; 12];
            theirs.read_exact(&mut pong).unwrap();
            assert_eq!(pong[..2], [0x8a, 0x86]);
            let said: Vec<u8> = pong[6..].iter().enumerate().map(|(at, byte)| byte ^ pong[2 + at % 4]).collect();
            assert_eq!(said, b"there?");
        }
    }

    #[test]
    fn what_is_said_is_one_masked_frame_and_an_end_is_heard() {
        let (mut socket, mut theirs) = pair();
        for words in ["short".to_owned(), "b".repeat(126), "c".repeat(65_535), "d".repeat(70_000)] {
            assert!(socket.say(&words));
            let mut head = [0u8; 2];
            theirs.read_exact(&mut head).unwrap();
            assert_eq!((head[0], head[1] & 0x80), (0x81, 0x80));
            let size = match head[1] & 0x7f {
                126 => {
                    let mut size = [0u8; 2];
                    theirs.read_exact(&mut size).unwrap();
                    u16::from_be_bytes(size) as usize
                }
                127 => {
                    let mut size = [0u8; 8];
                    theirs.read_exact(&mut size).unwrap();
                    u64::from_be_bytes(size) as usize
                }
                size => size as usize,
            };
            assert_eq!(size, words.len());
            let (mut mask, mut body) = ([0u8; 4], vec![0u8; size]);
            theirs.read_exact(&mut mask).unwrap();
            theirs.read_exact(&mut body).unwrap();
            assert!(body.iter().enumerate().map(|(at, byte)| byte ^ mask[at % 4]).eq(words.bytes()));
        }
        assert!(socket.read().is_empty() && !socket.gone(), "a wake for nothing is nothing");
        theirs.write_all(&plain(8, true, &[3, 232])).unwrap();
        socket.read();
        assert!(socket.gone() && !socket.say("after"));
        let (mut socket, theirs) = pair();
        drop(theirs);
        socket.read();
        assert!(socket.gone());
    }
}
