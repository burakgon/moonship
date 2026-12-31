//! The control channel of an emulator: gRPC, which is HTTP/2 with protobuf in
//! it, on this computer alone. Only what that takes is here. A call that was
//! refused is known by its ending without an answer.
use super::proto::Message;
use std::collections::HashMap;
use std::io::{self, BufReader, Read, Write};
use std::net::{Ipv4Addr, Shutdown, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

const DATA: u8 = 0;
const HEADERS: u8 = 1;
const RESET: u8 = 3;
const SETTINGS: u8 = 4;
const PING: u8 = 6;
const GOAWAY: u8 = 7;
const WINDOW: u8 = 8;
/// As much as the emulator may send without being told that it was read.
const ROOM: u32 = 1 << 30;
/// The longest part of a message in one frame: what every side takes.
const PART: usize = 16_384;
/// A picture of the largest screen, and more.
const LONGEST: usize = 128 << 20;

/// What a call is given: each message, and at its end nothing.
type Hears = Box<dyn FnMut(Option<Vec<u8>>) + Send>;

struct Shared {
    to: Mutex<Out>,
    hears: Mutex<HashMap<u32, Hears>>,
    /// How much may still be sent, in all and in each call.
    room: Mutex<Room>,
    wider: Condvar,
    ended: AtomicBool,
    /// The call that was refused last, and why.
    why: Mutex<Option<(u32, String)>>,
}

struct Out {
    socket: TcpStream,
    next: u32,
}

struct Room {
    all: i64,
    first: i64,
    each: HashMap<u32, i64>,
}

pub struct Channel {
    shared: Arc<Shared>,
    token: Mutex<String>,
}

impl Drop for Channel {
    fn drop(&mut self) {
        let _ = self.shared.to.lock().unwrap().socket.shutdown(Shutdown::Both);
    }
}

fn frame(kind: u8, flags: u8, stream: u32, body: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(body.len() + 9);
    out.extend(&(body.len() as u32).to_be_bytes()[1..]);
    out.extend([kind, flags]);
    out.extend(stream.to_be_bytes());
    out.extend(body);
    out
}

/// One line of a head, in full, as HPACK has one that nobody need remember.
fn line(out: &mut Vec<u8>, name: &str, value: &str) {
    let length = |out: &mut Vec<u8>, n: usize| {
        if n < 127 {
            out.push(n as u8);
            return;
        }
        out.push(127);
        let mut rest = n - 127;
        while rest >= 128 {
            out.push((rest % 128) as u8 | 0x80);
            rest /= 128;
        }
        out.push(rest as u8);
    };
    out.push(0);
    for part in [name, value] {
        length(out, part.len());
        out.extend(part.as_bytes());
    }
}

/// The words that a call was refused with, out of the head that ends it. The
/// emulator was told not to shorten its lines, so they stand there in full:
/// after their name, and how long they are.
fn refusal(head: &[u8]) -> Option<String> {
    let name = b"grpc-message";
    let at = head.windows(name.len()).position(|part| part == name)? + name.len();
    let (&first, mut rest) = head.get(at..)?.split_first()?;
    let mut length = usize::from(first & 0x7f);
    if length == 127 {
        for by in (0..21).step_by(7) {
            let (&more, after) = rest.split_first()?;
            rest = after;
            length += usize::from(more & 0x7f) << by;
            if more < 0x80 {
                break;
            }
        }
    }
    let said = std::str::from_utf8(rest.get(..length)?).ok().filter(|_| first < 0x80)?.trim();
    let end = said.char_indices().nth(400).map_or(said.len(), |(at, _)| at);
    (!said.is_empty()).then(|| said[..end].to_owned())
}

impl Channel {
    /// Comes to the emulator that listens on `port`, with the word it knows
    /// this login by.
    pub fn connect(port: u16, token: &str) -> io::Result<Self> {
        let socket = TcpStream::connect_timeout(&(Ipv4Addr::LOCALHOST, port).into(), Duration::from_secs(2))?;
        socket.set_nodelay(true)?;
        let from = socket.try_clone()?;
        let mut first = b"PRI * HTTP/2.0\r\n\r\nSM\r\n\r\n".to_vec();
        // Its own table of heads is not needed, and a wide window is.
        let mut settings = Vec::new();
        for (what, value) in [(1u16, 0u32), (4, ROOM)] {
            settings.extend(what.to_be_bytes());
            settings.extend(value.to_be_bytes());
        }
        first.extend(frame(SETTINGS, 0, 0, &settings));
        first.extend(frame(WINDOW, 0, 0, &ROOM.to_be_bytes()));
        (&socket).write_all(&first)?;
        let shared = Arc::new(Shared {
            to: Mutex::new(Out { socket, next: 1 }),
            hears: Mutex::default(),
            room: Mutex::new(Room { all: 65_535, first: 65_535, each: HashMap::new() }),
            wider: Condvar::new(),
            ended: AtomicBool::new(false),
            why: Mutex::default(),
        });
        let mine = shared.clone();
        std::thread::Builder::new().name("emulator-hears".into()).spawn(move || {
            let _ = mine.hear(BufReader::with_capacity(1 << 16, from));
            mine.end();
        })?;
        Ok(Self { shared, token: Mutex::new(token.to_owned()) })
    }

    /// Has the calls from now on come in with another word.
    pub fn renew(&self, token: String) {
        *self.token.lock().unwrap() = token;
    }

    pub fn is_open(&self) -> bool {
        !self.shared.ended.load(Ordering::Relaxed)
    }

    /// Begins a call, and says its first message where there is one. With
    /// `last` it says no other.
    fn begin(&self, method: &str, message: Option<&Message>, last: bool, hears: Hears) -> io::Result<u32> {
        if !self.is_open() {
            return Err(io::ErrorKind::NotConnected.into());
        }
        let mut head = Vec::with_capacity(256);
        line(&mut head, ":method", "POST");
        line(&mut head, ":scheme", "http");
        line(&mut head, ":path", &format!("/android.emulation.control.EmulatorController/{method}"));
        line(&mut head, ":authority", "localhost");
        line(&mut head, "content-type", "application/grpc");
        line(&mut head, "te", "trailers");
        line(&mut head, "authorization", &format!("Bearer {}", self.token.lock().unwrap()));
        let stream = {
            // Streams are to come in the order of their numbers.
            let mut to = self.shared.to.lock().unwrap();
            let stream = to.next;
            to.next += 2;
            self.shared.hears.lock().unwrap().insert(stream, hears);
            let mut room = self.shared.room.lock().unwrap();
            let first = room.first;
            room.each.insert(stream, first);
            drop(room);
            to.socket.write_all(&frame(HEADERS, 4, stream, &head))?;
            stream
        };
        if let Some(message) = message {
            self.shared.say(stream, message, last)?;
        }
        Ok(stream)
    }

    /// Asks once and waits.
    pub fn ask(&self, method: &str, message: &Message, within: Duration) -> Result<Vec<u8>, String> {
        let (tell, told) = mpsc::channel();
        let stream = self.begin(method, Some(message), true, Box::new(move |said| drop(tell.send(said)))).map_err(|_| "The emulator has ended.".to_owned())?;
        match told.recv_timeout(within) {
            Ok(Some(answer)) => Ok(answer),
            Ok(None) => Err(self.refused(Some(stream)).unwrap_or_else(|| "The emulator refused.".into())),
            Err(_) => {
                self.leave(stream);
                Err("The emulator does not answer.".into())
            }
        }
    }

    /// Why this call was refused, or the last one that was: in the emulator's
    /// own words, where it had some.
    pub fn refused(&self, stream: Option<u32>) -> Option<String> {
        let mut last = self.shared.why.lock().unwrap();
        last.take_if(|(of, _)| stream.is_none_or(|stream| stream == *of)).map(|(_, why)| format!("The emulator refused: {why}"))
    }

    /// Says something that nobody waits for.
    pub fn tell(&self, method: &str, message: &Message) -> io::Result<()> {
        self.begin(method, Some(message), true, Box::new(drop)).map(drop)
    }

    /// Has each message of an answer that goes on.
    pub fn follow(&self, method: &str, message: &Message, hears: impl FnMut(Option<Vec<u8>>) + Send + 'static) -> io::Result<u32> {
        self.begin(method, Some(message), true, Box::new(hears))
    }

    /// A call that goes on being said.
    pub fn open(&self, method: &str) -> io::Result<u32> {
        self.begin(method, None, false, Box::new(drop))
    }

    pub fn say(&self, stream: u32, message: &Message) -> io::Result<()> {
        self.shared.say(stream, message, false)
    }

    /// Ends a call before it has ended itself.
    pub fn leave(&self, stream: u32) {
        self.shared.hears.lock().unwrap().remove(&stream);
        self.shared.room.lock().unwrap().each.remove(&stream);
        let _ = self.shared.send(&frame(RESET, 0, stream, &8u32.to_be_bytes()));
    }
}

impl Shared {
    fn send(&self, bytes: &[u8]) -> io::Result<()> {
        self.to.lock().unwrap().socket.write_all(bytes)
    }

    fn say(&self, stream: u32, message: &Message, last: bool) -> io::Result<()> {
        let mut whole = Vec::with_capacity(message.0.len() + 5);
        whole.push(0);
        whole.extend((message.0.len() as u32).to_be_bytes());
        whole.extend(&message.0);
        let mut rest = whole.as_slice();
        while !rest.is_empty() {
            let (part, more) = rest.split_at(self.take(stream, rest.len().min(PART))?);
            rest = more;
            self.send(&frame(DATA, u8::from(last && rest.is_empty()), stream, part))?;
        }
        Ok(())
    }

    /// Waits until some of `most` may go, and takes that.
    fn take(&self, stream: u32, most: usize) -> io::Result<usize> {
        let until = Instant::now() + Duration::from_secs(3);
        let mut room = self.room.lock().unwrap();
        loop {
            let each = *room.each.get(&stream).ok_or(io::ErrorKind::BrokenPipe)?;
            let free = room.all.min(each).min(most as i64);
            if free > 0 {
                room.all -= free;
                *room.each.get_mut(&stream).unwrap() -= free;
                return Ok(free as usize);
            }
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() || self.ended.load(Ordering::Relaxed) {
                return Err(io::ErrorKind::TimedOut.into());
            }
            room = self.wider.wait_timeout(room, left).unwrap().0;
        }
    }

    fn hear(&self, mut from: impl Read) -> io::Result<()> {
        let mut begun: HashMap<u32, Vec<u8>> = HashMap::new();
        // How much was read since the emulator was last told so.
        let mut read = 0;
        loop {
            let mut head = [0; 9];
            from.read_exact(&mut head)?;
            let length = u32::from_be_bytes([0, head[0], head[1], head[2]]) as usize;
            let (kind, flags) = (head[3], head[4]);
            let stream = u32::from_be_bytes([head[5], head[6], head[7], head[8]]) & 0x7fff_ffff;
            let mut body = vec![0; length];
            from.read_exact(&mut body)?;
            let number = |at: usize| body.get(at..at + 4).map_or(0, |four| u32::from_be_bytes([four[0], four[1], four[2], four[3]]));
            match kind {
                DATA => {
                    read += length;
                    let last = flags & 1 != 0;
                    if length > 0 && !last {
                        self.send(&frame(WINDOW, 0, stream, &(length as u32).to_be_bytes()))?;
                    }
                    if read > (ROOM / 4) as usize {
                        self.send(&frame(WINDOW, 0, 0, &(read as u32).to_be_bytes()))?;
                        read = 0;
                    }
                    let whole = begun.entry(stream).or_default();
                    whole.extend(&body);
                    while let Some(size) = whole.get(1..5).map(|four| u32::from_be_bytes([four[0], four[1], four[2], four[3]]) as usize) {
                        if size > LONGEST {
                            return Err(io::ErrorKind::InvalidData.into());
                        }
                        if whole.len() < size + 5 {
                            break;
                        }
                        let rest = whole.split_off(size + 5);
                        let mut message = std::mem::replace(whole, rest);
                        message.drain(..5);
                        self.tell(stream, Some(message));
                    }
                    if last {
                        begun.remove(&stream);
                        self.over(stream);
                    }
                }
                HEADERS if flags & 1 != 0 => {
                    begun.remove(&stream);
                    if let Some(why) = refusal(&body) {
                        *self.why.lock().unwrap() = Some((stream, why));
                    }
                    self.over(stream);
                }
                RESET => {
                    begun.remove(&stream);
                    self.over(stream);
                }
                SETTINGS if flags & 1 == 0 => {
                    for one in body.as_chunks::<6>().0 {
                        if one[..2] == [0, 4] {
                            let first = i64::from(u32::from_be_bytes([one[2], one[3], one[4], one[5]]));
                            let mut room = self.room.lock().unwrap();
                            let more = first - room.first;
                            room.first = first;
                            room.each.values_mut().for_each(|each| *each += more);
                            self.wider.notify_all();
                        }
                    }
                    self.send(&frame(SETTINGS, 1, 0, &[]))?;
                }
                PING if flags & 1 == 0 => self.send(&frame(PING, 1, 0, &body))?,
                WINDOW => {
                    let more = i64::from(number(0) & 0x7fff_ffff);
                    let mut room = self.room.lock().unwrap();
                    if stream == 0 {
                        room.all += more;
                    } else if let Some(each) = room.each.get_mut(&stream) {
                        *each += more;
                    }
                    self.wider.notify_all();
                }
                GOAWAY => return Ok(()),
                _ => {}
            }
        }
    }

    /// Tells it without holding the others up: it may begin a call itself.
    fn tell(&self, stream: u32, said: Option<Vec<u8>>) {
        let hears = self.hears.lock().unwrap().remove(&stream);
        if let Some(mut hears) = hears {
            let more = said.is_some();
            hears(said);
            if more && self.room.lock().unwrap().each.contains_key(&stream) {
                self.hears.lock().unwrap().insert(stream, hears);
            }
        }
    }

    fn over(&self, stream: u32) {
        self.tell(stream, None);
        self.room.lock().unwrap().each.remove(&stream);
    }

    fn end(&self) {
        self.ended.store(true, Ordering::Relaxed);
        self.wider.notify_all();
        let all: Vec<Hears> = self.hears.lock().unwrap().drain().map(|(_, hears)| hears).collect();
        all.into_iter().for_each(|mut hears| hears(None));
    }
}

#[cfg(test)]
mod tests {
    use super::super::proto;
    use super::*;
    use std::net::TcpListener;

    /// Longer than one byte says how long it is.
    const REFUSED: &str = "Rejected shared memory handle 'file:///home/a/x.rgba': it resolves to '/home/a/x.rgba', which is not inside a directory that the emulator allows for shared memory regions.";

    /// An emulator that knows four calls: one that is answered, one that is
    /// refused, one that is refused with a reason, and one that goes on.
    fn emulator() -> (u16, mpsc::Receiver<(u8, u32, Vec<u8>)>) {
        let listens = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let port = listens.local_addr().unwrap().port();
        let (tell, told) = mpsc::channel();
        std::thread::spawn(move || {
            let (mut socket, _) = listens.accept().unwrap();
            let mut first = [0; 24];
            socket.read_exact(&mut first).unwrap();
            assert_eq!(&first, b"PRI * HTTP/2.0\r\n\r\nSM\r\n\r\n");
            // So narrow that a longer message has to wait.
            socket.write_all(&frame(SETTINGS, 0, 0, &[0, 4, 0, 0, 0, 20])).unwrap();
            let mut head = [0; 9];
            while socket.read_exact(&mut head).is_ok() {
                let mut body = vec![0; u32::from_be_bytes([0, head[0], head[1], head[2]]) as usize];
                socket.read_exact(&mut body).unwrap();
                let stream = u32::from_be_bytes([head[5], head[6], head[7], head[8]]);
                if head[3] == HEADERS {
                    let asked = String::from_utf8_lossy(&body).into_owned();
                    assert!(asked.contains("Bearer word"), "{asked}");
                    socket.write_all(&frame(HEADERS, 4, stream, b"\x88")).unwrap();
                    if asked.contains("getStatus") {
                        let message = Message::new().text(1, "37.3").int(3, 1);
                        let mut whole = vec![0];
                        whole.extend((message.0.len() as u32).to_be_bytes());
                        whole.extend(message.0);
                        // In two parts, cut where it is worst.
                        socket.write_all(&frame(DATA, 0, stream, &whole[..3])).unwrap();
                        socket.write_all(&frame(DATA, 0, stream, &whole[3..])).unwrap();
                        socket.write_all(&frame(HEADERS, 5, stream, b"\x88")).unwrap();
                    } else if asked.contains("setGps") {
                        socket.write_all(&frame(HEADERS, 5, stream, b"\x88")).unwrap();
                    } else if asked.contains("getScreenshot") {
                        let mut head = vec![0x88];
                        line(&mut head, "grpc-status", "7");
                        line(&mut head, "grpc-message", REFUSED);
                        line(&mut head, "more", "x");
                        socket.write_all(&frame(HEADERS, 5, stream, &head)).unwrap();
                    } else if asked.contains("streamScreenshot") {
                        for _ in 0..3 {
                            socket.write_all(&frame(DATA, 0, stream, &[0, 0, 0, 0, 2, 40, 1, 0, 0, 0, 0, 0])).unwrap();
                        }
                        socket.write_all(&frame(RESET, 0, stream, &[0; 4])).unwrap();
                    }
                }
                if head[3] == DATA {
                    let more = (body.len() as u32).to_be_bytes();
                    socket.write_all(&frame(WINDOW, 0, stream, &more)).unwrap();
                    socket.write_all(&frame(WINDOW, 0, 0, &more)).unwrap();
                }
                let _ = tell.send((head[3], stream, body));
            }
        });
        (port, told)
    }

    #[test]
    fn a_call_is_answered_refused_or_goes_on_and_a_long_message_waits_for_room() {
        let (port, told) = emulator();
        let channel = Channel::connect(port, "word").unwrap();
        let second = Duration::from_secs(5);
        let answer = channel.ask("getStatus", &Message::new(), second).unwrap();
        let read = proto::Read::new(&answer);
        assert_eq!((read.text(1).as_str(), read.int(3)), ("37.3", 1));
        assert_eq!(channel.ask("getScreenshot", &Message::new(), second).unwrap_err(), format!("The emulator refused: {REFUSED}"));
        // Not with the words of another one.
        assert_eq!(channel.ask("setGps", &Message::new(), second).unwrap_err(), "The emulator refused.");
        let (tell, seen) = mpsc::channel();
        channel.follow("streamScreenshot", &Message::new(), move |said| drop(tell.send(said))).unwrap();
        let pictures: Vec<_> = std::iter::from_fn(|| seen.recv_timeout(second).unwrap()).collect();
        assert_eq!(pictures, [vec![40, 1], vec![], vec![40, 1], vec![], vec![40, 1], vec![]]);
        let input = channel.open("streamInputEvent").unwrap();
        channel.say(input, &Message::new().text(1, &"x".repeat(200))).unwrap();
        let mut whole = Vec::new();
        while whole.len() < 208 {
            let (kind, stream, body) = told.recv_timeout(second).unwrap();
            if kind == DATA && stream == input {
                assert!(body.len() <= 20, "no more than it has room for");
                whole.extend(body);
            }
        }
        assert_eq!(&whole[..8], [0, 0, 0, 0, 203, 10, 200, 1]);
        channel.leave(input);
        assert!(channel.say(input, &Message::new().int(1, 1)).is_err());
    }

    #[test]
    fn whoever_waits_is_told_that_it_ended() {
        let listens = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let port = listens.local_addr().unwrap().port();
        let channel = Channel::connect(port, "word").unwrap();
        let (tell, told) = mpsc::channel();
        channel.follow("streamScreenshot", &Message::new(), move |said| drop(tell.send(said))).unwrap();
        drop(listens.accept().unwrap());
        assert_eq!(told.recv_timeout(crate::patience::PATIENCE).unwrap(), None);
        while channel.is_open() {
            std::thread::yield_now();
        }
        assert!(channel.tell("setGps", &Message::new()).is_err());
    }
}
