//! The same event loop on both sides. A channel is a local Unix stream.
//! Never let a slow viewer hold up another channel. The sender can put a
//! fixed window of bytes into flight, and gets credit only after delivery.
//! One ready channel contributes at most one chunk a round.
use super::worker::Local;
use crate::{
    cli, settings, sys,
    wire::{Queue, Request},
};
use std::collections::HashMap;
use std::fs::File;
use std::io::{self, Read, Write};
use std::os::fd::{AsRawFd, RawFd};
use std::os::unix::net::UnixStream;
use std::time::{Duration, Instant};

const OPEN: u8 = 1;
const DATA: u8 = 2;
const CLOSE: u8 = 3;
const CREDIT: u8 = 4;
const PING: u8 = 5;
const PONG: u8 = 6;
const CHUNK: usize = 32 << 10;
const WINDOW: usize = 1 << 20;
const QUEUED: usize = 256 << 10;
const MARK: u8 = 7;
const ACK: u8 = 8;
const LEAVE: u8 = 9;
const RESERVE: usize = 16 << 10;
const MIN_FLIGHT: usize = 4096;
const STREAMS: usize = 256;
const MAX_REQUEST: usize = 16 << 20;
const MAX_PENDING: usize = 32 << 20;
const IDLE: Duration = Duration::from_secs(5);
const ACTIVE: Duration = Duration::from_secs(1);
const EXPIRED: Duration = Duration::from_secs(12);
const EMPTY: sys::Kevent = sys::Kevent {
    ident: 0,
    filter: 0,
    flags: 0,
    fflags: 0,
    data: 0,
    udata: 0,
};

fn invalid() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "invalid bridge frame")
}

// The local write queue cannot see bytes already inside SSH. Keep a
// bounded number of bytes and receipt markers in flight across all
// channels, with a small reserve for interactive messages. An ACK means
// the other end parsed the bytes. Per-viewer credit still requires delivery.
struct Flight {
    marks: std::collections::VecDeque<(u32, Instant, usize)>,
    serial: u32,
    bytes: usize,
    outstanding: usize,
    limit: usize,
    fastest: Duration,
    slow_rounds: u8,
    floor: Duration,
    mean: Duration,
    growing: bool,
    changed: Instant,
}

impl Flight {
    fn new() -> Self {
        Self {
            marks: Default::default(),
            serial: 0,
            bytes: 0,
            outstanding: 0,
            limit: CHUNK,
            fastest: Duration::MAX,
            slow_rounds: 0,
            floor: Duration::MAX,
            mean: Duration::ZERO,
            growing: true,
            changed: Instant::now(),
        }
    }
    fn full(&self) -> bool {
        self.outstanding >= self.limit || self.marks.len() >= 32
    }
    fn blocked(&self, bulk: bool) -> bool {
        self.full() && (bulk || self.bytes >= RESERVE)
    }
    fn quantum(&self) -> usize {
        if self.full() {
            1024
        } else {
            (self.limit / 16).clamp(1024, CHUNK)
        }
    }
    fn sent(&mut self, n: usize) -> Option<u32> {
        self.bytes += n;
        // Sample the first message even when it's just the greeting.
        let batch = (self.limit / 32).max(1024);
        if self.full() || self.serial != 0 && self.bytes < batch {
            return None;
        }
        self.serial = self.serial.wrapping_add(1);
        self.outstanding += self.bytes;
        self.marks
            .push_back((self.serial, Instant::now(), std::mem::take(&mut self.bytes)));
        Some(self.serial)
    }
    fn ack(&mut self, serial: u32) -> io::Result<()> {
        let (first, sent, n) = self.marks.pop_front().ok_or_else(invalid)?;
        if first != serial {
            return Err(invalid());
        }
        // Only a receipt for bytes sent after the last adjustment can
        // start a round. Sparse typing can still measure a shorter path.
        let round = sent >= self.changed && self.outstanding >= self.limit * 3 / 4;
        let now = Instant::now();
        self.observe(now.duration_since(sent), round);
        if round {
            self.changed = now;
        }
        self.outstanding -= n;
        Ok(())
    }
    // One raw observation per round trip, with very little queued on
    // our side. Back-to-back ACKs from the same burst, the decaying
    // average after a stall and occasional radio delays aren't evidence
    // of a longer path. A faster route still takes effect immediately.
    fn measure_floor(&mut self, delay: Duration) {
        if self.limit > 2 * MIN_FLIGHT || delay - self.fastest <= Duration::from_millis(6) {
            self.slow_rounds = 0;
            return;
        }
        let slack = (delay.min(self.floor) / 4).max(Duration::from_millis(6));
        if self.slow_rounds == 0 || self.floor.abs_diff(delay) > slack {
            self.floor = delay;
            self.slow_rounds = 1;
            return;
        }
        self.floor = delay.min(self.floor);
        self.slow_rounds += 1;
        if self.slow_rounds == 5 {
            self.fastest = self.floor;
            self.mean = self.floor;
            self.slow_rounds = 0;
            self.growing = true;
        }
    }
    fn observe(&mut self, delay: Duration, round: bool) {
        if delay < self.fastest / 2 || self.mean.is_zero() {
            // The old mean may still describe another path entirely.
            self.mean = delay;
            self.growing = true;
        } else {
            self.mean = (self.mean * 3 + delay) / 4;
        }
        self.fastest = self.fastest.min(delay);
        if delay - self.fastest <= Duration::from_millis(6) {
            self.slow_rounds = 0;
        }
        if !round {
            return;
        }
        self.measure_floor(delay);
        // During startup the tail of the previous burst can report
        // queueing even if the first new packet sees an empty link.
        let delay = if self.growing {
            delay
        } else {
            self.mean.max(delay)
        };
        let queued = delay - self.fastest;
        // Measure queueing above the path's own transit time. An 80 ms
        // route with no backlog has as much reason to grow as a LAN.
        let margin = (self.fastest / 20).clamp(Duration::from_millis(4), Duration::from_millis(6));
        if queued > 2 * margin {
            self.growing = false;
            let ratio = (self.fastest + margin / 2).as_secs_f64() / delay.as_secs_f64();
            self.limit = ((self.limit as f64 * ratio) as usize)
                .max(self.limit / 2)
                .max(MIN_FLIGHT);
        } else if queued < margin {
            // Bound each increase to three packets. Once the path
            // fills, smaller steps keep keystrokes ahead of the flood.
            let growth = if !self.growing {
                self.limit / 12
            } else if self.fastest > Duration::from_millis(60) && self.limit < WINDOW / 2 {
                self.limit * 3 / 4
            } else {
                self.limit / 4
            };
            self.limit = (self.limit
                + growth.clamp(if self.growing { 4096 } else { 1024 }, 3 * CHUNK))
            .min(WINDOW);
        } else {
            // Even an empty queue needs time to put a packet on the
            // wire. Probe slowly instead of stalling at a tiny window.
            self.limit = (self.limit + (self.limit / 16).max(1024)).min(WINDOW);
        }
    }
}

/// Recognize a local Write across arbitrary Unix socket read boundaries.
/// Keep only the frame length, never the user's input. A paste can span
/// many reads, and several small requests may arrive together.
#[derive(Default)]
struct RequestTags {
    length: [u8; 4],
    used: usize,
    remaining: usize,
    writing: bool,
    seen: bool,
    preview: bool,
}

impl RequestTags {
    fn includes_write(&mut self, mut bytes: &[u8]) -> bool {
        let mut input = false;
        if self.preview {
            self.remaining = self.remaining.saturating_sub(bytes.len());
            return false;
        }
        while !bytes.is_empty() {
            if self.remaining == 0 {
                let n = bytes.len().min(4 - self.used);
                self.length[self.used..self.used + n].copy_from_slice(&bytes[..n]);
                self.used += n;
                bytes = &bytes[n..];
                if self.used < 4 || bytes.is_empty() {
                    break;
                }
                self.remaining = u32::from_le_bytes(self.length) as usize;
                self.used = 0;
                if !std::mem::replace(&mut self.seen, true)
                    && (self.remaining == 21 && bytes[0] == Request::PREVIEW_TAG
                        || self.remaining == 9 && bytes[0] == Request::CHAT_TAG)
                {
                    // The browser's payload, or a chat's lines, are never a
                    // terminal request.
                    self.preview = true;
                    self.remaining = self.remaining.saturating_sub(bytes.len());
                    break;
                }
                self.writing = self.remaining != 0 && bytes[0] == Request::WRITE_TAG;
            }
            let n = bytes.len().min(self.remaining);
            input |= self.writing;
            self.remaining -= n;
            bytes = &bytes[n..];
        }
        input
    }
}

/// On the way to another computer: a request of the kinds the table beside
/// `who` names is held back until it is whole, so that it is read before
/// it goes; the bytes of every other request pass as they come. Once a
/// first request turned the stream into lines or bytes of another's (a
/// chat's, a preview's), as the other computer's side takes it, all that
/// follows passes.
#[derive(Default)]
struct Gate {
    head: Vec<u8>,
    passing: usize,
    held: Vec<u8>,
    holding: usize,
    seen: bool,
    after: bool,
    open: bool,
}

/// What a client's bytes are on the way.
enum Piece {
    Pass(Vec<u8>),
    Whole(Vec<u8>),
    /// A held request larger than any of its kind.
    Large,
    /// A chat's first read, before it is told whether its caller is
    /// inside: not yet through the gate.
    Chat(Vec<u8>),
}

/// Whether a first request of `length` bytes with `tag` turns the stream
/// into a chat's lines or a preview's bytes, as the other computer's side
/// of the Bridge takes it.
fn switches(tag: u8, length: usize) -> bool {
    tag == Request::CHAT_TAG && length == 9 || matches!(tag, Request::PREVIEW_TAG | 43) && length <= 21
}
/// The most of one held request: a project's files, and room for a
/// Helper's environment.
const HELD_MOST: usize = crate::projects::FILES_LIMIT + (256 << 10);
/// What the sending end said of the gates it judges, as it started this
/// end: none from one before 0.30.
fn told_gates() -> Option<&'static str> {
    static TOLD: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();
    TOLD.get_or_init(|| std::env::var(super::GATES_VAR).ok()).as_deref()
}

/// Who started this far end, as this computer's Core tells it: asked once,
/// on the first of a person's requests. sshd and Direct are a person's; a
/// Terminal's program is not, whatever it sets.
fn started_by() -> crate::who::Who {
    static WHO: std::sync::Mutex<Option<crate::who::Who>> = std::sync::Mutex::new(None);
    let mut kept = WHO.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some(who) = *kept {
        return who;
    }
    let who = crate::who::told(Some(std::process::id()));
    // One the Core did not answer is asked again next time.
    if who.lasting() {
        *kept = Some(who);
    }
    who
}

/// The most of a held request about talking: a recording, and its words.
const HELD_VOICE: usize = crate::hearing::MOST + (64 << 10);

/// How many requests about talking this host hears at once: one more is
/// told it is busy.
const VOICE_AT_ONCE: usize = 2;
static VOICE_NOW: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

impl Gate {
    fn feed(&mut self, bytes: &[u8]) -> Vec<Piece> {
        let mut pieces = Vec::new();
        let pass = |pieces: &mut Vec<Piece>, bytes: &[u8]| match pieces.last_mut() {
            Some(Piece::Pass(last)) => last.extend_from_slice(bytes),
            _ => pieces.push(Piece::Pass(bytes.to_vec())),
        };
        let mut at = 0;
        while at < bytes.len() {
            if self.open {
                pass(&mut pieces, &bytes[at..]);
                break;
            }
            if self.holding > 0 {
                let n = (bytes.len() - at).min(self.holding);
                self.held.extend_from_slice(&bytes[at..at + n]);
                (self.holding, at) = (self.holding - n, at + n);
                if self.holding == 0 {
                    pieces.push(Piece::Whole(std::mem::take(&mut self.held)));
                    self.open = self.after;
                }
                continue;
            }
            if self.passing > 0 {
                let n = (bytes.len() - at).min(self.passing);
                pass(&mut pieces, &bytes[at..at + n]);
                (self.passing, at) = (self.passing - n, at + n);
                if self.passing == 0 {
                    self.open = self.after;
                }
                continue;
            }
            // A request's length, then its tag.
            let n = (5 - self.head.len()).min(bytes.len() - at).min(if self.head.len() < 4 { 4 - self.head.len() } else { 1 });
            self.head.extend_from_slice(&bytes[at..at + n]);
            at += n;
            if self.head.len() < 4 {
                continue;
            }
            let length = u32::from_le_bytes(self.head[..4].try_into().unwrap()) as usize;
            if length == 0 {
                pass(&mut pieces, &std::mem::take(&mut self.head));
                continue;
            }
            if self.head.len() < 5 {
                continue;
            }
            let tag = self.head[4];
            let first = !std::mem::replace(&mut self.seen, true);
            self.after = first && switches(tag, length);
            let head = std::mem::take(&mut self.head);
            if crate::who::gated(tag) {
                if length > if tag == Request::VOICE_TAG { HELD_VOICE } else { HELD_MOST } {
                    pieces.push(Piece::Large);
                    return pieces;
                }
                (self.held, self.holding) = (head, length - 1);
                if self.holding == 0 {
                    pieces.push(Piece::Whole(std::mem::take(&mut self.held)));
                    self.open = self.after;
                }
            } else {
                pass(&mut pieces, &head);
                self.passing = length - 1;
                if self.passing == 0 {
                    self.open = self.after;
                }
            }
        }
        pieces
    }
}

struct Channel {
    // Only a fresh host stream may become a development preview. Once
    // switched it terminates at the relay, never the Moonship Core.
    fresh: bool,
    preview: bool,
    // Upload credit is negotiated per preview. An older local supervisor
    // relays requests transparently and cannot receive reverse credits.
    duplex: bool,
    outgoing: RequestTags,
    /// Whether a client here speaks for a program: a chat it opens on the
    /// other computer is told so. Asked once it opens one.
    inside: Option<bool>,
    /// The process at the other end of a client here, and who it is, as
    /// this computer's Core tells: asked once it asks what only a person
    /// may, on a thread of its own, and kept where the answer lasts.
    peer: Option<u32>,
    who: Option<crate::who::Who>,
    /// The answer for the request that waits for it, kept or not, and who
    /// the client is then for a chat (`who::told_and_judged`).
    told: Option<crate::who::Who>,
    judged: Option<crate::who::Who>,
    asking: bool,
    gate: Gate,
    /// What came through the gate and waits for who asked, in its order:
    /// this channel is not read meanwhile.
    stalled: std::collections::VecDeque<Piece>,
    /// What may go to the other computer: at most a quantum a round, as
    /// any bytes go, so that a held request never holds up typing.
    out: Queue,
    /// A preview's zero credit, owed once its request went.
    credit: bool,
    /// Refused here: told why, and closed once what went before it went.
    refused: bool,
    bulk: bool,
    socket: UnixStream,
    read: bool,
    ready: Queue,
    partial: Queue,
    closing: bool,
    available: usize,
    delivered: usize,
}

pub(super) enum Side<'a> {
    Client(&'a Local<'a>),
    Host(super::worker::Keeper, &'a std::os::unix::net::UnixDatagram),
}
// An idle route costs one small exchange per five seconds. With a
// live viewer we must also recognize a connection that stops moving
// without closing the pipe. A slow transfer is still making progress.
struct Heartbeat {
    sent: Instant,
    waiting: bool,
    progress: Instant,
    reported: Option<Instant>,
    last_write: Option<Instant>,
    tolerance: Duration,
    serial: u32,
}
impl Heartbeat {
    fn new(now: Instant) -> Self {
        Self {
            sent: now - IDLE,
            waiting: false,
            progress: now,
            reported: None,
            last_write: None,
            tolerance: EXPIRED,
            serial: 0,
        }
    }

    fn poll(&mut self, now: Instant, active: bool) -> io::Result<(Option<u32>, Duration)> {
        let interval = if active { ACTIVE } else { IDLE };
        if !self.waiting {
            if now < self.sent + interval {
                return Ok((None, self.sent + interval - now));
            }
            self.sent = now;
            self.progress = now;
            self.waiting = true;
            self.serial = self.serial.wrapping_add(1);
            return Ok((Some(self.serial), if active { self.tolerance } else { EXPIRED }));
        }
        let mut until = self.sent + EXPIRED;
        if active {
            let mut limit = self.progress + self.tolerance;
            if let Some(key) = self.last_write {
                // A ping may already be in flight as the user types. Allow
                // the ordered stream to deliver that line without replay.
                // More input cannot postpone recovery indefinitely.
                let grace =
                    (key + Duration::from_secs(2)).min(self.sent + Duration::from_millis(6500));
                limit = limit.max(self.sent + Duration::from_secs(5)).max(grace);
            }
            until = until.min(limit);
        }
        if now >= until {
            return Err(io::Error::new(io::ErrorKind::TimedOut, "bridge heartbeat expired"));
        }
        Ok((None, until - now))
    }

    fn reply(&mut self, now: Instant) -> Option<Duration> {
        if !self.waiting {
            return None;
        }
        self.waiting = false;
        // Replies are ordered. A pong sent before a keystroke says
        // nothing about whether that keystroke crossed the network.
        if self.last_write.is_some_and(|at| at <= self.sent) {
            self.last_write = None;
        }
        let elapsed = now - self.sent;
        // Eight round trips give a high-latency path time to recover
        // from loss. A single slow reply extends the next deadline.
        self.tolerance = (elapsed * 8).clamp(Duration::from_secs(2), EXPIRED);
        if self.reported.is_some_and(|at| now - at < IDLE) {
            return None;
        }
        self.reported = Some(now);
        Some(elapsed)
    }
}

struct Link<'a> {
    stop: RawFd,
    stopped: bool,
    keeper: Option<super::worker::Keeper>,
    events: sys::Kqueue,
    reader: File,
    writer: File,
    input: Queue,
    output: Queue,
    channels: HashMap<u32, Channel>,
    ids: HashMap<RawFd, u32>,
    next: u32,
    slow: bool,
    flight: Flight,
    pending: usize,
    local: Option<&'a Local<'a>>,
    heartbeat: Heartbeat,
    /// Where each question to this computer's Core of who asked comes back,
    /// for which channel.
    asks: HashMap<RawFd, (u32, UnixStream)>,
}

fn listen(q: &sys::Kqueue, fd: RawFd, read: bool) -> io::Result<()> {
    q.change(
        fd as usize,
        sys::EVFILT_READ,
        if read { sys::EV_ADD } else { sys::EV_DELETE },
        0,
    )
}

/// Return true only for an explicit local disconnect.
pub(super) fn run(reader: File, writer: File, side: Side<'_>) -> io::Result<bool> {
    let (local, keeper, stop) = match side {
        Side::Client(client) => (Some(client), None, client.stop.as_raw_fd()),
        Side::Host(keeper, stop) => (None, Some(keeper), stop.as_raw_fd()),
    };
    let events = sys::Kqueue::new()?;
    if let Some(k) = keeper {
        events.change(
            k.pid as usize,
            sys::EVFILT_PROC,
            sys::EV_ADD | sys::EV_ONESHOT,
            sys::NOTE_EXIT,
        )?;
        k.check()?;
    }
    for file in [&reader, &writer] {
        sys::set_nonblocking(file.as_raw_fd())?;
    }
    listen(&events, reader.as_raw_fd(), true)?;
    if let Some(host) = local {
        listen(&events, host.clients.as_raw_fd(), true)?;
    }
    listen(&events, stop, true)?;
    Link {
        stop,
        stopped: false,
        keeper,
        events,
        reader,
        writer,
        input: Queue::default(),
        output: Queue::default(),
        channels: HashMap::new(),
        ids: HashMap::new(),
        next: 1,
        slow: false,
        flight: Flight::new(),
        pending: 0,
        local,
        heartbeat: Heartbeat::new(Instant::now()),
        asks: HashMap::new(),
    }
    .serve()
}

impl Link<'_> {
    fn packet(&mut self, kind: u8, id: u32, data: &[u8]) {
        self.output.push(&[kind]);
        self.output.push(&id.to_le_bytes());
        self.output.push(&(data.len() as u32).to_le_bytes());
        self.output.push(data);
    }

    fn add(&mut self, id: u32, socket: UnixStream) -> io::Result<()> {
        if self.channels.len() >= STREAMS || self.channels.contains_key(&id) || id == 0 {
            return Err(invalid());
        }
        let fd = socket.as_raw_fd();
        socket.set_nonblocking(true)?;
        let read = !self.slow && !self.flight.blocked(false);
        if read {
            listen(&self.events, fd, true)?;
        }
        self.ids.insert(fd, id);
        self.channels.insert(
            id,
            Channel {
                fresh: true,
                preview: false,
                duplex: false,
                outgoing: RequestTags::default(),
                inside: None,
                peer: None,
                who: None,
                told: None,
                judged: None,
                asking: false,
                gate: Gate::default(),
                stalled: Default::default(),
                out: Queue::default(),
                credit: false,
                refused: false,
                socket,
                read,
                bulk: false,
                ready: Queue::default(),
                partial: Queue::default(),
                closing: false,
                available: WINDOW,
                delivered: 0,
            },
        );
        Ok(())
    }

    fn remove(&mut self, id: u32, notify: bool) {
        if let Some(ch) = self.channels.remove(&id) {
            self.pending -= ch.partial.len() + ch.ready.len();
            let fd = ch.socket.as_raw_fd();
            self.ids.remove(&fd);
            if ch.read {
                let _ = listen(&self.events, fd, false);
            }
            if notify {
                self.packet(CLOSE, id, &[]);
            }
        }
    }

    fn watch(&mut self, id: u32) -> io::Result<()> {
        let Some(ch) = self.channels.get_mut(&id) else {
            return Ok(());
        };
        let read = !self.slow && !self.flight.blocked(ch.bulk) && !ch.closing && ch.available > 0 && ch.stalled.is_empty() && ch.out.is_empty();
        if ch.read != read {
            listen(&self.events, ch.socket.as_raw_fd(), read)?;
            ch.read = read;
        }
        Ok(())
    }

    fn refresh(&mut self) -> io::Result<()> {
        for id in self.channels.keys().copied().collect::<Vec<_>>() {
            self.watch(id)?;
        }
        Ok(())
    }

    fn send(&mut self, id: u32, buffer: &mut [u8]) -> io::Result<()> {
        let Some(ch) = self.channels.get_mut(&id) else {
            return Ok(());
        };
        if !ch.read {
            return Ok(());
        }
        match ch.socket.read(&mut buffer[..self.flight.quantum().min(ch.available)]) {
            Ok(n @ 1..) => {
                // A chat opened from here says whether its caller is inside,
                // whatever the caller wrote there.
                let chat = |b: &[u8]| b.len() >= 5 && b[..4] == 9u32.to_le_bytes() && b[4] == Request::CHAT_TAG;
                let opens_chat = self.local.is_some() && !ch.outgoing.seen && chat(&buffer[..n]);
                if opens_chat && n < 13 {
                    self.remove(id, true);
                    return Ok(());
                }
                if self.local.is_none() || ch.duplex {
                    ch.available -= n;
                } else if ch.outgoing.includes_write(&buffer[..n]) {
                    self.heartbeat.last_write = Some(Instant::now());
                }
                ch.bulk = n >= 1024;
                let negotiate = ch.outgoing.preview && !ch.duplex && ch.outgoing.remaining == 0;
                if negotiate {
                    ch.duplex = true;
                }
                let blocked = (self.flight.full(), self.flight.blocked(false));
                if self.local.is_some() {
                    // From this computer to another: what only a person
                    // asks is read whole first, by the table beside `who`,
                    // and all goes as the window lets it.
                    ch.credit |= negotiate;
                    if opens_chat {
                        ch.stalled.push_back(Piece::Chat(buffer[..n].to_vec()));
                    } else {
                        let pieces = ch.gate.feed(&buffer[..n]);
                        ch.stalled.extend(pieces);
                    }
                    self.go_on(id);
                    self.release(id);
                } else {
                    self.packet(DATA, id, &buffer[..n]);
                    if negotiate {
                        // The zero-byte credit costs no window and is harmless
                        // to an older peer. Send only after the whole request.
                        self.packet(CREDIT, id, &0u32.to_le_bytes());
                    }
                    if let Some(mark) = self.flight.sent(n) {
                        self.packet(MARK, mark, &[]);
                    }
                }
                if blocked != (self.flight.full(), self.flight.blocked(false)) {
                    self.refresh()?;
                } else {
                    self.watch(id)?;
                }
            }
            Err(e) if matches!(e.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted) => {}
            _ => self.remove(id, true),
        }
        Ok(())
    }

    fn accept(&mut self) -> io::Result<()> {
        let local = self.local.unwrap();
        let socket = match local.clients.accept() {
            Ok((s, _)) => s,
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => return Ok(()),
            Err(e) => return Err(e),
        };
        if self.channels.len() >= STREAMS {
            return Ok(());
        }
        let id = self.next;
        self.next = self.next.checked_add(1).ok_or_else(invalid)?;
        // Who speaks is known here, at the first hop, and nowhere after.
        let peer = sys::peer_pid(socket.as_raw_fd());
        self.add(id, socket)?;
        if let Some(ch) = self.channels.get_mut(&id) {
            ch.peer = peer;
        }
        self.packet(OPEN, id, &[]);
        Ok(())
    }

    /// Who a client here is, for the request that waits: as this
    /// computer's Core told it, or none yet, asked on a thread of its own
    /// so that no other channel waits for the Core meanwhile.
    fn who_now(&mut self, id: u32) -> Option<crate::who::Who> {
        let ch = self.channels.get_mut(&id)?;
        if let Some(who) = ch.who.or_else(|| ch.told.take()) {
            return Some(who);
        }
        if ch.asking {
            return None;
        }
        let peer = ch.peer;
        let asked = UnixStream::pair().and_then(|(mine, theirs)| {
            mine.set_nonblocking(true)?;
            listen(&self.events, mine.as_raw_fd(), true)?;
            std::thread::Builder::new().name("who-asked".into()).spawn(move || {
                let (told, judged) = crate::who::told_and_judged(peer);
                let _ = (&theirs).write_all(format!("{}\n{}", told.word(), judged.word()).as_bytes());
            })?;
            Ok(mine)
        });
        match asked {
            Ok(mine) => {
                ch.asking = true;
                self.asks.insert(mine.as_raw_fd(), (id, mine));
                None
            }
            // Not asked at all: as from a Core that did not answer.
            Err(_) => Some(crate::who::Who::Silent),
        }
    }

    /// The Core's answer for the channel that waits for it: kept where it
    /// lasts, used once where it does not, and the channel goes on.
    fn answered(&mut self, fd: RawFd) -> io::Result<()> {
        let Some((id, mut mine)) = self.asks.remove(&fd) else { return Ok(()) };
        let _ = listen(&self.events, fd, false);
        let mut word = [0; 128];
        let n = mine.read(&mut word).unwrap_or(0);
        let words = std::str::from_utf8(&word[..n]).unwrap_or_default();
        let (who, judged) = match words.split_once('\n') {
            _ if n == 0 => (crate::who::Who::Silent, crate::who::Who::Silent),
            Some((told, judged)) => (crate::who::Who::parse(told), crate::who::Who::parse(judged)),
            None => (crate::who::Who::parse(words), crate::who::Who::parse(words)),
        };
        let Some(ch) = self.channels.get_mut(&id) else { return Ok(()) };
        ch.asking = false;
        ch.told = Some(who);
        ch.judged = Some(judged);
        if who.lasting() {
            ch.who = Some(who);
        }
        // What it lets go leaves in the rounds that follow, as the window
        // lets it.
        self.go_on(id);
        self.watch(id)
    }

    /// Takes what waits in a channel here as far as it can go: into what
    /// may leave, as it came or marked as a program's, or refused, where
    /// only a person asks it and this computer's Core does not say a person
    /// asks. Stops where the answer is not in yet.
    fn go_on(&mut self, id: u32) {
        use crate::who::Need;
        loop {
            let Some(ch) = self.channels.get_mut(&id) else { return };
            match ch.stalled.front() {
                None => return,
                Some(Piece::Pass(_)) => {
                    let Some(Piece::Pass(bytes)) = ch.stalled.pop_front() else { return };
                    ch.out.push(&bytes);
                }
                Some(Piece::Large) => {
                    return self.refuse(id, "This request is too large to send to another computer.".into());
                }
                // A chat opened from here says whether its caller is
                // inside, whatever the caller wrote there.
                Some(Piece::Chat(bytes)) => {
                    let inside = match (bytes[9..13] != [0; 4], ch.inside) {
                        (true, _) => true,
                        (false, Some(inside)) => inside,
                        // Only Moonship's own program is ever a person's.
                        (false, None) if !crate::chat::moonship_peer(ch.peer) => true,
                        (false, None) => {
                            let peer = ch.peer;
                            let Some(who) = self.who_now(id) else { return };
                            let Some(ch) = self.channels.get_mut(&id) else { return };
                            // From a Core of 0.28, as that version judged it.
                            let judged = ch.judged.take().filter(|_| who == crate::who::Who::Older).unwrap_or(who);
                            let inside = crate::chat::inside_as(peer, judged);
                            if who.lasting() {
                                ch.inside = Some(inside);
                            }
                            inside
                        }
                    };
                    let Some(ch) = self.channels.get_mut(&id) else { return };
                    let Some(Piece::Chat(mut bytes)) = ch.stalled.pop_front() else { return };
                    bytes[9..13].copy_from_slice(&u32::from(inside).to_le_bytes());
                    for piece in ch.gate.feed(&bytes).into_iter().rev() {
                        ch.stalled.push_front(piece);
                    }
                }
                Some(Piece::Whole(frame)) => {
                    let request = Request::decode(&frame[4..]);
                    let anyone = request.as_ref().is_some_and(|request| crate::who::need(request) == Need::Anyone);
                    let goes = if anyone {
                        Ok(None)
                    } else {
                        let Some(who) = self.who_now(id) else { return };
                        if who.person() {
                            Ok(None)
                        } else {
                            // One this computer cannot read is not sent for a program.
                            request.ok_or_else(|| who.refusal("send this request to another computer")).and_then(|request| crate::who::for_program(&request, who))
                        }
                    };
                    let Some(ch) = self.channels.get_mut(&id) else { return };
                    let Some(Piece::Whole(frame)) = ch.stalled.pop_front() else { return };
                    match goes {
                        Ok(None) => ch.out.push(&frame),
                        Ok(Some(marked)) => ch.out.push(&marked.encode()),
                        Err(reason) => return self.refuse(id, reason),
                    }
                }
            }
        }
    }

    /// Sends at most a quantum of what a channel here has to go, counted
    /// in the window as any bytes are; then a preview's credit, once its
    /// request went whole.
    fn release(&mut self, id: u32) {
        let quantum = self.flight.quantum();
        let Some(ch) = self.channels.get_mut(&id) else { return };
        let n = ch.out.len().min(quantum);
        let bytes = ch.out.as_slice()[..n].to_vec();
        ch.out.take(n);
        let credit = ch.credit && ch.out.is_empty() && ch.stalled.is_empty();
        if credit {
            ch.credit = false;
        }
        let closes = ch.refused && ch.out.is_empty() && !ch.closing;
        if closes {
            ch.closing = true;
        }
        for chunk in bytes.chunks(CHUNK) {
            self.packet(DATA, id, chunk);
        }
        if credit {
            // The zero-byte credit costs no window and is harmless to an
            // older peer. Send only after the whole request.
            self.packet(CREDIT, id, &0u32.to_le_bytes());
        }
        if n > 0 && let Some(mark) = self.flight.sent(n) {
            self.packet(MARK, mark, &[]);
        }
        if closes {
            self.packet(CLOSE, id, &[]);
            let _ = self.deliver(id);
        }
    }

    /// Each round, a quantum more of what waits to go, from each channel
    /// that has some, while the window lets bulk go: whether more could go
    /// at once.
    fn pump(&mut self) -> io::Result<bool> {
        let waiting: Vec<u32> = self.channels.iter().filter(|(_, ch)| !ch.out.is_empty()).map(|(&id, _)| id).collect();
        if waiting.is_empty() || self.slow || self.flight.blocked(true) {
            return Ok(false);
        }
        let blocked = (self.flight.full(), self.flight.blocked(false));
        for &id in &waiting {
            self.release(id);
            self.watch(id)?;
        }
        if blocked != (self.flight.full(), self.flight.blocked(false)) {
            self.refresh()?;
        }
        Ok(self.channels.values().any(|ch| !ch.out.is_empty()) && !self.flight.blocked(true))
    }

    /// Tells a client here why its request does not go, after what the
    /// other computer answered it before, and closes its channel once what
    /// went before the request went: the words go as any answer does, and
    /// nothing of the request, or of what follows it, reaches the other
    /// computer. What the other computer answers after is not heard.
    fn refuse(&mut self, id: u32, reason: String) {
        let Some(ch) = self.channels.get_mut(&id) else { return };
        let words = crate::wire::Reply::Failed { reason }.encode();
        ch.ready.push(&words);
        ch.refused = true;
        ch.stalled.clear();
        ch.credit = false;
        self.pending += words.len();
        if ch.out.is_empty() {
            self.release(id);
        }
        let _ = self.watch(id);
        let _ = self.deliver(id);
    }

    fn deliver(&mut self, id: u32) -> io::Result<()> {
        let Some(ch) = self.channels.get_mut(&id) else {
            return Ok(());
        };
        let before = ch.ready.len();
        if flush(&self.events, &mut ch.socket, &mut ch.ready).is_err() {
            self.pending -= before - ch.ready.len();
            self.remove(id, true);
            return Ok(());
        }
        let n = before - ch.ready.len();
        self.pending -= n;
        if ch.ready.is_empty() && ch.closing {
            self.remove(id, false);
        } else if self.local.is_some() || ch.duplex {
            ch.delivered += n;
            if ch.delivered >= WINDOW / 8 {
                let bytes = std::mem::take(&mut ch.delivered) as u32;
                self.packet(CREDIT, id, &bytes.to_le_bytes());
            }
        }
        Ok(())
    }

    fn receive(&mut self, kind: u8, id: u32, bytes: &[u8]) -> io::Result<()> {
        match kind {
            LEAVE if self.local.is_some() && bytes.is_empty() && id == 0 => self.stopped = true,
            MARK if bytes.is_empty() => self.packet(ACK, id, &[]),
            ACK if bytes.is_empty() => {
                let blocked = self.flight.full();
                self.flight.ack(id)?;
                if blocked != self.flight.full() {
                    self.refresh()?;
                }
            }
            PING if self.local.is_none() && bytes.is_empty() => self.packet(PONG, id, &[]),
            PONG if self.local.is_some() && bytes.is_empty() && self.heartbeat.serial == id => {
                if let Some(delay) = self.heartbeat.reply(Instant::now()) {
                    self.local.unwrap().measured(delay);
                }
            }
            OPEN if self.local.is_none() && bytes.is_empty() => match cli::connect_running()? {
                Some(socket) => {
                    self.keeper.ok_or_else(invalid)?.check()?;
                    self.add(id, socket)?;
                }
                None => return Err(io::Error::other("remote Core exited")),
            },
            CLOSE if bytes.is_empty() => {
                if let Some(ch) = self.channels.get_mut(&id) {
                    ch.closing = true;
                    self.watch(id)?;
                    self.deliver(id)?;
                }
            }
            CREDIT if bytes.len() == 4 => {
                if let Some(ch) = self.channels.get_mut(&id) {
                    let n = u32::from_le_bytes(bytes.try_into().unwrap()) as usize;
                    if self.local.is_some() && !ch.duplex {
                        return Err(invalid());
                    }
                    if ch.preview && n == 0 {
                        ch.duplex = true;
                    }
                    if n > WINDOW - ch.available {
                        return Err(invalid());
                    }
                    ch.available += n;
                    self.watch(id)?;
                }
            }
            DATA if !bytes.is_empty() => {
                let Some(ch) = self.channels.get_mut(&id) else {
                    return Ok(());
                }; // crossed a close
                if ch.refused {
                    return Ok(()); // crossed a refusal
                }
                if ch.closing {
                    return Err(invalid());
                }
                let before = ch.ready.len() + ch.partial.len();
                if self.local.is_some() || ch.preview {
                    if ch.ready.len() + bytes.len() > WINDOW {
                        // A stalled browser upload may close its own stream,
                        // never the user's terminals.
                        if ch.preview {
                            self.remove(id, true);
                            return Ok(());
                        }
                        return Err(invalid());
                    }
                    ch.ready.push(bytes);
                } else {
                    // Only the host creates an environment. Never pass
                    // another machine's shell, PATH or secrets to its Core.
                    ch.partial.push(bytes);
                    loop {
                        let request = match ch.partial.take_frame(MAX_REQUEST) {
                            Ok(Some(frame)) => {
                                // A person's request from a sender that does not
                                // judge it: refused, whatever it is.
                                if let Some(&tag) = frame.first()
                                    && super::PERSONS.iter().any(|(of, _)| *of == tag)
                                    && let Err(reason) = super::served(tag, told_gates(), started_by())
                                {
                                    self.pending = self.pending - before + ch.ready.len() + ch.partial.len();
                                    self.remove(id, false);
                                    let (read, mut write) = UnixStream::pair()?;
                                    self.add(id, read)?;
                                    let _ = write.write_all(&crate::wire::Reply::Failed { reason }.encode());
                                    return Ok(());
                                }
                                let first = std::mem::take(&mut ch.fresh);
                                // A chat's own socket, its lines passed through.
                                // A client may say its first line without waiting:
                                // what came after the request goes to the chat.
                                if first && frame.len() == 9
                                    && let Some(Request::Chat { id: terminal, inside }) = Request::decode(&frame)
                                {
                                    let rest = ch.partial.as_slice().to_vec();
                                    self.pending = self.pending - before + ch.ready.len() + ch.partial.len();
                                    self.remove(id, false);
                                    // Terminal numbers are this Keeper's.
                                    self.keeper.ok_or_else(invalid)?.check()?;
                                    let Ok((read, write)) = UnixStream::pair() else {
                                        self.packet(CLOSE, id, &[]);
                                        return Ok(());
                                    };
                                    self.add(id, read)?;
                                    if let Some(ch) = self.channels.get_mut(&id) {
                                        ch.fresh = false;
                                        ch.preview = true;
                                        ch.ready.push(&rest);
                                    }
                                    self.pending += rest.len();
                                    crate::chat::bridge(write, terminal, inside);
                                    if !rest.is_empty() {
                                        self.deliver(id)?;
                                    }
                                    return Ok(());
                                }
                                if first
                                    && frame.len() <= 21
                                    && ch.partial.is_empty()
                                    && let Some(
                                        request @ (Request::DevelopmentServers
                                        | Request::Preview { .. }),
                                    ) = Request::decode(&frame)
                                {
                                    let service = match request {
                                        Request::Preview { service } => Some(service),
                                        _ => None,
                                    };
                                    self.pending = self.pending - before + ch.ready.len();
                                    self.remove(id, false);
                                    // Refuse a new preview without interrupting the
                                    // terminal if the OS cannot allocate another pair.
                                    let Ok((read, write)) = UnixStream::pair() else {
                                        self.packet(CLOSE, id, &[]);
                                        return Ok(());
                                    };
                                    self.add(id, read)?;
                                    if let Some(ch) = self.channels.get_mut(&id) {
                                        ch.fresh = false;
                                        ch.preview = true;
                                    }
                                    super::preview::serve(write, service);
                                    return Ok(());
                                }
                                // Hearing has a thread of its own, and its stream while
                                // one is heard (`crate::hear::serve`).
                                if first
                                    && ch.partial.is_empty()
                                    && frame.first() == Some(&Request::HEAR_TAG)
                                    && frame.len() <= 512
                                    && let Some(Request::Hear(words)) = Request::decode(&frame)
                                {
                                    self.pending = self.pending - before + ch.ready.len();
                                    self.remove(id, false);
                                    let Ok((read, write)) = UnixStream::pair() else {
                                        self.packet(CLOSE, id, &[]);
                                        return Ok(());
                                    };
                                    self.add(id, read)?;
                                    if let Some(ch) = self.channels.get_mut(&id) {
                                        ch.fresh = false;
                                    }
                                    crate::hear::serve(write, words);
                                    return Ok(());
                                }
                                // Resolve the Terminal on the socket already pinned to this
                                // Keeper. Repository and file work use one-shot streams,
                                // outside the interactive queue. No shell arguments.
                                if first && ch.partial.is_empty()
                                    && matches!((frame.first(), frame.len()),
                                        (Some(&Request::REVIEW_TAG), ..=256) | (Some(&Request::WORKSPACE_TAG), ..=4608)
                                        | (Some(&Request::RECORD_TAG), ..=crate::review::record::REQUEST_LIMIT)
                                        | (Some(&Request::DOCUMENT_TAG), ..=crate::review::files::REQUEST_LIMIT)
                                        | (Some(&Request::PROJECTS_TAG), ..=crate::projects::FILES_LIMIT))
                                    && let Some(operation @ (Request::Review(_) | Request::Record(_) | Request::Workspace(_) | Request::Document(_) | Request::Projects(_))) = Request::decode(&frame)
                                {
                                    self.pending = self.pending - before + ch.ready.len();
                                    let core = ch.socket.try_clone();
                                    self.remove(id, false);
                                    let (Ok(core), Ok((read, write))) = (core, UnixStream::pair()) else {
                                        self.packet(CLOSE, id, &[]);
                                        return Ok(());
                                    };
                                    self.add(id, read)?;
                                    self.channels.get_mut(&id).unwrap().fresh = false;
                                    match operation {
                                        Request::Record(call) => crate::review::record::serve(core,write,*call),
                                        Request::Review(call) => crate::review::serve(core, write, call),
                                        Request::Projects(call) => crate::projects::serve(core, write, call),
                                        Request::Workspace(call) => crate::review::workspaces::serve(core, write, call),
                                        Request::Document(call) => crate::review::files::serve(core, write, *call),
                                        _ => unreachable!(),
                                    }
                                    return Ok(());
                                }
                                // A catalog has a dedicated, one-shot stream. Keep CLI
                                // startup off both the SSH loop and the PTY event loop.
                                // What a plan has left is asked of the agent's own
                                // program, for seconds: the same way; and its
                                // version, of its program and the network.
                                // The list of MCP servers: agents' own lists are read for
                                // it, and a server is tried; the same way.
                                if frame.first() == Some(&Request::PROFILES_TAG)
                                    && let Some(Request::Profiles { words }) = Request::decode(&frame)
                                    && words.first().is_some_and(|word| word == "mcp")
                                {
                                    self.pending = self.pending - before + ch.ready.len() + ch.partial.len();
                                    self.remove(id, false);
                                    let Ok((read, mut write)) = UnixStream::pair() else {
                                        self.packet(CLOSE, id, &[]);
                                        return Ok(());
                                    };
                                    self.add(id, read)?;
                                    std::thread::spawn(move || {
                                        use crate::{mcp_list::asked, wire::Reply};
                                        const OLDER: &str = "The computer you connect from has an older Moonship: update it there to set up MCP servers here.";
                                        let words: Vec<&str> = words.iter().map(String::as_str).collect();
                                        let may = if asked::needs_person(&words) { super::judged(super::GATE_MCP, asked::CANNOT, OLDER, told_gates(), started_by()) } else { Ok(()) };
                                        let reply = may.and_then(|()| asked::asked(&words[1..])).map_or_else(|reason| Reply::Failed { reason }, |text| Reply::Text { text });
                                        let _ = write.write_all(&reply.encode());
                                    });
                                    return Ok(());
                                }
                                // Talking heard here for the window there (0.30): a
                                // recording and a service, for seconds; the same way.
                                if frame.first() == Some(&Request::VOICE_TAG)
                                    && let Some(Request::Voice { words, payload }) = Request::decode(&frame)
                                {
                                    self.pending = self.pending - before + ch.ready.len() + ch.partial.len();
                                    self.remove(id, false);
                                    let (read, mut write) = UnixStream::pair()?;
                                    self.add(id, read)?;
                                    use std::sync::atomic::Ordering;
                                    use crate::wire::Reply;
                                    // A few at once: each holds a recording and a service's time.
                                    if VOICE_NOW.fetch_add(1, Ordering::AcqRel) >= VOICE_AT_ONCE {
                                        VOICE_NOW.fetch_sub(1, Ordering::AcqRel);
                                        let _ = write.write_all(&Reply::Failed { reason: "This computer is hearing other recordings: try again in a moment.".into() }.encode());
                                        return Ok(());
                                    }
                                    let spawned = std::thread::Builder::new().name("voice-serve".into()).spawn(move || {
                                        let reply = crate::hearing::serve(&words, &payload).map_or_else(|reason| Reply::Failed { reason }, |text| Reply::Text { text });
                                        let _ = write.write_all(&reply.encode());
                                        VOICE_NOW.fetch_sub(1, Ordering::AcqRel);
                                    });
                                    if spawned.is_err() {
                                        VOICE_NOW.fetch_sub(1, Ordering::AcqRel);
                                    }
                                    return Ok(());
                                }
                                let slow = Some(&frame).filter(|frame| frame.len() <= 512).and_then(|frame| Request::decode(frame));
                                if let Some(request @ (Request::Models { .. } | Request::Usage { .. } | Request::Versions { .. })) = slow {
                                    self.pending = self.pending - before + ch.ready.len() + ch.partial.len();
                                    self.remove(id, false);
                                    let (read, mut write) = UnixStream::pair()?;
                                    self.add(id, read)?;
                                    std::thread::spawn(move || {
                                        use crate::wire::Reply;
                                        let reply = match request {
                                            Request::Usage { profile, fresh } => crate::usage::of(&profile, fresh).map_or_else(|reason| Reply::Failed { reason }, |text| Reply::Text { text }),
                                            Request::Versions { profile, fresh } => crate::versions::of(&profile, fresh).map_or_else(|reason| Reply::Failed { reason }, |text| Reply::Text { text }),
                                            Request::Models { agent } => Reply::Text { text: crate::models::encode(&crate::models::discover(&agent)) },
                                            _ => return,
                                        };
                                        let _ = write.write_all(&reply.encode());
                                    });
                                    return Ok(());
                                }
                                host_request(&frame)
                            }
                            Ok(None) => break,
                            Err(()) => Err(invalid()),
                        };
                        match request {
                            Ok(encoded) => ch.ready.push(&encoded),
                            Err(_) => {
                                self.pending = self.pending - before + ch.ready.len() + ch.partial.len();
                                self.remove(id, true);
                                return Ok(());
                            }
                        }
                    }
                }
                self.pending = self.pending - before + ch.ready.len() + ch.partial.len();
                if self.pending > MAX_PENDING {
                    self.remove(id, true);
                } else if !ch.ready.is_empty() {
                    self.deliver(id)?;
                }
            }
            _ => return Err(invalid()),
        }
        Ok(())
    }

    fn read_link(&mut self, buffer: &mut [u8]) -> io::Result<()> {
        let n = match self.reader.read(buffer) {
            Ok(0) => return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "SSH connection ended")),
            Ok(n) => n,
            Err(e) if matches!(e.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted) => return Ok(()),
            Err(e) => return Err(e),
        };
        if self.heartbeat.waiting {
            self.heartbeat.progress = Instant::now();
        }
        self.input.push(&buffer[..n]);
        // Keep the input allocation across rounds. The packet body
        // borrows it until receive returns.
        let mut input = std::mem::take(&mut self.input);
        while input.len() >= 9 {
            let raw = input.as_slice();
            let id = u32::from_le_bytes(raw[1..5].try_into().unwrap());
            let len = u32::from_le_bytes(raw[5..9].try_into().unwrap()) as usize;
            if len > CHUNK {
                return Err(invalid());
            }
            if raw.len() < len + 9 {
                break;
            }
            self.receive(raw[0], id, &raw[9..9 + len])?;
            input.take(9 + len);
        }
        self.input = input;
        Ok(())
    }

    fn leave(&mut self) -> io::Result<bool> {
        if self.local.is_none() {
            // Tell the client this is deliberate before closing the
            // encrypted pipe, so the supervisor will not redial it.
            self.packet(LEAVE, 0, &[]);
            let q = sys::Kqueue::new()?;
            let until = Instant::now() + Duration::from_secs(3);
            while !self.output.is_empty() && Instant::now() < until {
                flush(&q, &mut self.writer, &mut self.output)?;
                if !self.output.is_empty() {
                    q.wait(&mut [EMPTY; 2], Some(until.saturating_duration_since(Instant::now())))?;
                }
            }
        }
        Ok(true)
    }

    fn serve(mut self) -> io::Result<bool> {
        let mut batch = [EMPTY; 64];
        let mut buf = vec![0; 2 * CHUNK];
        loop {
            let timeout = if self.local.is_some() {
                let active = !self.channels.is_empty();
                let (ping, after) = match self.heartbeat.poll(Instant::now(), active) {
                    Ok(next) => next,
                    Err(_) => {
                        // The reply may already be buffered when a busy
                        // event loop wakes. Give that reply priority over
                        // expiring the channel. The reader is nonblocking.
                        self.read_link(&mut buf)?;
                        if self.stopped {
                            return Ok(true);
                        }
                        self.heartbeat
                            .poll(Instant::now(), !self.channels.is_empty())?
                    }
                };
                if let Some(serial) = ping {
                    self.packet(PING, serial, &[]);
                }
                Some(after)
            } else {
                None
            };
            if !self.output.is_empty() {
                flush(&self.events, &mut self.writer, &mut self.output)?;
            }
            let slow = self.output.len() >= if self.slow { QUEUED / 4 } else { QUEUED };
            if self.slow != slow {
                self.slow = slow;
                self.refresh()?;
            }
            // More of a held request goes in the next round: not now, if
            // the window or the link are full.
            let timeout = if self.pump()? { Some(Duration::ZERO) } else { timeout };
            let n = self.events.wait(&mut batch, timeout)?;
            if batch[..n].iter().any(|e| e.filter == sys::EVFILT_PROC) {
                return Ok(false);
            }
            for event in &batch[..n] {
                let fd = event.ident as RawFd;
                if fd == self.reader.as_raw_fd() {
                    self.read_link(&mut buf)?;
                    if self.stopped {
                        return Ok(true);
                    }
                } else if fd == self.writer.as_raw_fd() {
                    continue;
                } else if fd == self.stop {
                    return self.leave();
                } else if self.local.is_some_and(|l| l.clients.as_raw_fd() == fd) {
                    self.accept()?;
                } else if self.asks.contains_key(&fd) {
                    self.answered(fd)?;
                } else if let Some(id) = self.ids.get(&fd).copied() {
                    if event.filter == sys::EVFILT_READ {
                        self.send(id, &mut buf)?;
                    } else {
                        self.deliver(id)?;
                    }
                }
            }
        }
    }
}

fn flush(q: &sys::Kqueue, stream: &mut (impl Write + AsRawFd), out: &mut Queue) -> io::Result<()> {
    while !out.is_empty() {
        match stream.write(out.as_slice()) {
            Ok(0) => return Err(io::ErrorKind::WriteZero.into()),
            Ok(n) => out.take(n),
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                q.change(
                    stream.as_raw_fd() as usize,
                    sys::EVFILT_WRITE,
                    sys::EV_ADD | sys::EV_ONESHOT,
                    0,
                )?;
                break;
            }
            Err(e) => return Err(e),
        }
    }
    Ok(())
}

fn host_request(frame: &[u8]) -> io::Result<Vec<u8>> {
    use crate::consult::Call;
    let host_shell = || {
        let (shell, folder, mut vars) = cli::new_shell(&settings::current());
        vars.retain(|v| !v.starts_with("SSH_") && !v.starts_with("MOONSHIP_TERMINAL="));
        (shell, folder, vars)
    };
    let mut request = Request::decode(frame).ok_or_else(invalid)?;
    if let Request::Helper { argv, .. } | Request::Open { argv, .. } | Request::WorkspaceProgram { argv, .. } = &mut request {
        // Resolve only here. The viewer may have a different installation.
        crate::agents::pin(argv);
    }
    match &mut request {
        Request::WorkspaceProgram { argv, env, .. } => {
            // Never substitute HOME for a stale workspace path. The Core
            // checks both fields together against its own saved catalog.
            let (shell, _, vars) = host_shell();
            if argv.is_empty() {
                *argv = shell;
            }
            *env = vars;
        }
        Request::Open { argv, cwd, env }
        | Request::Helper { argv, cwd, env, .. }
        | Request::Beside { argv, cwd, env, .. }
        | Request::Restore { argv, cwd, env } => {
            let (shell, folder, vars) = host_shell();
            if argv.is_empty() {
                *argv = shell;
            }
            if cwd.is_empty() || !std::path::Path::new(cwd).is_absolute() || !std::path::Path::new(cwd).is_dir() {
                *cwd = folder;
            }
            *env = vars;
        }
        Request::Consult(Call::StartIn { env, .. }) => {
            // The host's Core compares the expected path with its own live
            // terminal. A client's shell environment is never forwarded.
            *env = host_shell().2;
            env.retain(|v| v.split_once('=').is_some_and(|(k, _)| !crate::core::foreign(k)));
        }
        Request::Consult(Call::Ask { question, env } | Call::Start { question, env } | Call::AskTab { question, env } | Call::StartTab { question, env })
        | Request::LegacyConsult(Call::Ask { question, env } | Call::Start { question, env }) => {
            // Only the Core on the host knows the opening Terminal's folder.
            question.cwd.clear();
            *env = host_shell().2;
            env.retain(|v| v.split_once('=').is_some_and(|(k, _)| !crate::core::foreign(k)));
        }
        Request::LegacyConsult(Call::Get { .. })
        | Request::Consult(
            Call::Get { .. } | Call::Inbox { .. } | Call::WaitInbox { .. } | Call::Overview
            | Call::Reply { .. } | Call::HumanReply { .. } | Call::Continue { .. } | Call::Cancel { .. }
            | Call::Resume { .. } | Call::Collected { .. },
        ) => {}
        // Neither protocol allows a Bridge to act as the running Helper.
        Request::Consult(_) | Request::LegacyConsult(_) => return Err(invalid()),
        Request::DevelopmentServers | Request::Preview { .. } | Request::Chat { .. } | Request::Review(_) | Request::Record(_) | Request::Workspace(_) | Request::Projects(_) | Request::Document(_) => return Err(invalid()),
        // Local administrative commands never travel through a Bridge.
        Request::ToolContext { .. } | Request::ToolFolder { .. } | Request::ToolCall { .. } |
        Request::Shutdown | Request::Handoff | Request::Owner { .. } | Request::Who { .. } | Request::Report { .. } | Request::QuestionEvent { .. } | Request::Runs { .. } | Request::Gate { .. } | Request::Shows { .. } | Request::FarEnd { .. } => return Err(invalid()),
        _ => {}
    }
    Ok(request.encode())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_remote_client_cannot_claim_a_local_tool_session() {
        for request in [
            Request::ToolContext { turn: String::new() },
            Request::ToolFolder { terminal: 2, turn: String::new() },
            Request::ToolCall { terminal: 2, turn: "123".into(), call: crate::consult::Call::Inbox { parent: 2 } },
        ] {
            let frame = request.encode();
            assert_eq!(Request::decode(&frame[4..]), Some(request));
            assert!(host_request(&frame[4..]).is_err());
        }
    }

    #[test]
    fn what_runs_a_profile_is_told_to_this_computers_own_clients_alone() {
        // It carries what a profile adds to the environment, which may be a key.
        let request = Request::Runs { profile: "claude@work".into() };
        let frame = request.encode();
        assert_eq!(Request::decode(&frame[4..]), Some(request));
        assert!(host_request(&frame[4..]).is_err());
    }

    #[test]
    fn previews_are_never_reinterpreted_by_the_core() {
        for request in [Request::DevelopmentServers, Request::Preview { service: [7;16] }] {
            let frame = request.encode();
            assert!(host_request(&frame[4..]).is_err());
            assert!(Request::decode(&[&frame[4..], &[1]].concat()).is_none());
        }
        assert!(Request::decode(&[44, 0, 0, 0, 0]).is_none());
    }
    #[test]
    fn bound_task_forwards_only_the_folder_precondition_and_rebuilds_the_environment() {
        use crate::consult::{Call,Question};
        for tab in [true,false] {
            let frame=Request::Consult(Call::StartIn {
                question:Question{parent:42,cwd:"/host/source".into(),..Question::default()},
                env:vec!["CLIENT_PRIVATE=test".into()],tab
            }).encode();
            let forwarded=host_request(&frame[4..]).unwrap();
            let Some(Request::Consult(Call::StartIn{question,env,tab:actual}))=Request::decode(&forwarded[4..])
                else {panic!("expected project-bound task")};
            assert_eq!(actual,tab);
            assert_eq!(question.cwd,"/host/source");
            assert_eq!(question.parent,42);
            assert!(!env.iter().any(|v|v=="CLIENT_PRIVATE=test"));
            assert!(host_request(&Request::LegacyConsult(Call::StartIn{question,env,tab}).encode()[4..]).is_err());
        }
    }
    #[test]
    fn both_consultation_protocols_use_the_host_environment_and_reject_helper_actions() {
        use crate::consult::{Call, Question};
        for wrap in [Request::LegacyConsult, Request::Consult] {
            let frame = wrap(Call::Ask {
                question: Question { cwd: "/client/project".into(), ..Question::default() },
                env: vec!["CLIENT_PRIVATE=test".into()],
            }).encode();
            let forwarded = host_request(&frame[4..]).unwrap();
            assert_eq!(forwarded[4], frame[4]);
            let Some(Request::LegacyConsult(Call::Ask { question, env }) | Request::Consult(Call::Ask { question, env })) =
                Request::decode(&forwarded[4..]) else { panic!("lost remote question") };
            assert!(question.cwd.is_empty());
            assert!(!env.iter().any(|s| s == "CLIENT_PRIVATE=test"));
            assert!(host_request(&wrap(Call::Next).encode()[4..]).is_err());
            assert!(host_request(&wrap(Call::Say { task: true, text: "edit".into(), key: "x".into() }).encode()[4..]).is_err());
        }
    }
    #[test]
    fn a_silent_route_expires_sooner_for_a_viewer_but_a_slow_route_can_keep_moving() {
        let t = Instant::now();
        let s = Duration::from_secs;
        let mut pulse = Heartbeat::new(t);
        assert_eq!(pulse.poll(t, false).unwrap(), (Some(1), s(12)));
        let latency = Duration::from_millis(10);
        assert_eq!(pulse.reply(t + latency), Some(latency));
        assert_eq!(pulse.poll(t + s(1), false).unwrap(), (None, s(4)));
        assert_eq!(pulse.poll(t + s(1), true).unwrap(), (Some(2), s(2)));
        pulse.progress = t + s(2);
        assert_eq!(pulse.poll(t + s(3), true).unwrap(), (None, s(1)));
        assert!(pulse.poll(t + s(4), true).is_err());
        assert_eq!(pulse.reply(t + s(4)), None);
        assert_eq!(pulse.poll(t + s(4), true).unwrap(), (Some(3), s(12)));
        pulse.progress = t + s(15);
        assert!(pulse.poll(t + s(16), true).is_err());
    }

    #[test]
    fn preview_credit_waits_for_a_complete_request_and_ignores_all_browser_bytes() {
        let preview = Request::Preview { service: [8; 16] }.encode();
        let write = Request::Write {
            id: 3,
            bytes: vec![1],
        }
        .encode();
        for i in 0..preview.len() {
            let mut tags = RequestTags::default();
            assert!(!tags.includes_write(&preview[..i]));
            assert!(!tags.preview || tags.remaining != 0);
            assert!(!tags.includes_write(&preview[i..]));
            assert!(tags.preview && tags.remaining == 0);
            assert!(!tags.includes_write(&write));
        }
        let mut tags = RequestTags::default();
        assert!(tags.includes_write(&write));
        assert!(!tags.includes_write(&preview));
        assert!(!tags.preview);
    }

    #[test]
    fn write_detection_spans_split_headers_and_ignores_tags_inside_other_requests() {
        let ordinary = Request::Read {
            id: 4,
            history: false,
        }
        .encode();
        let write = Request::Write {
            id: 1,
            bytes: vec![4; 270],
        }
        .encode();
        let burst = [&ordinary[..], &write, &ordinary].concat();
        for n in 1..=burst.len() {
            let mut tags = RequestTags::default();
            for (i, part) in burst.chunks(n).enumerate() {
                let first = i * n;
                let intersects =
                    first < ordinary.len() + write.len() && first + part.len() > ordinary.len() + 4;
                assert_eq!(tags.includes_write(part), intersects);
            }
            assert!(!tags.includes_write(&ordinary));
        }
    }

    #[test]
    fn only_a_pong_after_the_write_clears_its_bounded_grace_period() {
        let t = Instant::now();
        let ms = Duration::from_millis;
        let mut pulse = Heartbeat::new(t);
        pulse.poll(t, true).unwrap();
        pulse.last_write = Some(t + ms(5));
        pulse.reply(t + ms(9));
        pulse.poll(t + ms(1000), true).unwrap();
        assert_eq!(pulse.poll(t + ms(4000), true).unwrap(), (None, ms(2000)));
        pulse.last_write = Some(t + ms(5900));
        assert_eq!(pulse.poll(t + ms(6000), true).unwrap(), (None, ms(1500)));
        pulse.last_write = Some(t + ms(7400));
        assert!(pulse.poll(t + ms(7500), true).is_err());
        pulse.reply(t + ms(7501));
        pulse.poll(t + ms(7502), true).unwrap();
        pulse.reply(t + ms(7510));
        assert!(pulse.last_write.is_none());
        assert_eq!(pulse.poll(t + ms(8600), true).unwrap(), (Some(4), ms(2000)));
    }

    #[test]
    fn a_long_fast_path_can_fill_its_pipe_without_filling_a_slow_path_with_old_output() {
        let mut link = Flight::new();
        let long = Duration::from_millis(80);
        for _ in 0..20 {
            link.observe(long, true);
        }
        assert_eq!(link.limit, WINDOW);
        for _ in 0..12 {
            link.observe(long + Duration::from_millis(80), true);
        }
        assert!(link.limit <= CHUNK);
        for _ in 0..10 {
            link.observe(Duration::from_millis(2), true);
        }
        assert!(link.limit > CHUNK);
    }

    #[test]
    fn sustained_longer_route_can_deliver_a_burst_again() {
        let mut link = Flight::new();
        let ms = Duration::from_millis;
        for _ in 0..16 {
            link.observe(ms(8), true);
        }
        // The socket remains open as the same terminal moves from Wi-Fi
        // to a higher-latency path. A brief pause must not be enough.
        for _ in 0..10 {
            link.observe(ms(115), true);
        }
        assert_eq!(link.fastest, ms(8));
        assert_eq!(link.limit, MIN_FLIGHT);
        for _ in 0..22 {
            link.observe(ms(115), true);
        }
        assert_eq!(link.fastest, ms(115));
        assert!(link.limit >= WINDOW / 2);
        link.observe(ms(8), true);
        assert_eq!(link.fastest, ms(8));
    }

    #[test]
    fn delay_spikes_at_the_smallest_window_dont_replace_a_clean_sample() {
        let mut link = Flight::new();
        let ms = Duration::from_millis;
        link.observe(ms(8), true);
        for _ in 0..12 {
            for delay in [110, 120, 190, 8] {
                link.observe(ms(delay), true);
            }
            assert_eq!(link.fastest, ms(8));
            assert!(link.limit <= CHUNK);
        }
    }

    #[test]
    fn stale_or_sparse_receipts_do_not_count_as_separate_slow_rounds() {
        let ms = Duration::from_millis;
        let mut link = Flight::new();
        link.observe(ms(8), false);
        link.limit = MIN_FLIGHT;
        for _ in 0..4 {
            link.observe(ms(115), true);
        }
        for _ in 0..64 {
            link.observe(ms(115), false);
        }
        assert_eq!(link.fastest, ms(8));
        assert_eq!(link.limit, MIN_FLIGHT);
        link.observe(ms(8), false);
        for _ in 0..4 {
            link.observe(ms(115), true);
        }
        assert_eq!(link.fastest, ms(8));
        link.observe(ms(115), true);
        assert_eq!(link.fastest, ms(115));
        let before = link.limit;
        link.observe(ms(8), false);
        assert_eq!(link.mean, ms(8));
        assert_eq!(link.limit, before);
        link.observe(ms(8), true);
        assert!(link.limit > before);
    }

    #[test]
    fn varying_queue_delays_cannot_establish_a_new_path() {
        let ms = Duration::from_millis;
        let mut link = Flight::new();
        link.observe(ms(8), false);
        link.limit = MIN_FLIGHT;
        for _ in 0..10 {
            for delay in [20, 45, 70] {
                link.observe(ms(delay), true);
            }
        }
        assert_eq!(link.fastest, ms(8));
        assert_eq!(link.limit, MIN_FLIGHT);
    }

    #[test]
    fn a_small_serialization_cost_does_not_pin_a_long_path_to_the_minimum() {
        let ms = Duration::from_millis;
        let mut link = Flight::new();
        link.observe(ms(40), false);
        link.limit = MIN_FLIGHT;
        for _ in 0..24 {
            link.observe(ms(44), true);
        }
        assert_eq!(link.fastest, ms(40));
        assert!(link.limit > 16 * 1024);
    }

    #[test]
    fn the_smallest_window_still_allows_input_before_bulk_resumes() {
        let mut link = Flight::new();
        link.limit = MIN_FLIGHT;
        let mut serials = vec![];
        while !link.full() {
            assert_eq!(link.quantum(), 1024);
            if let Some(serial) = link.sent(link.quantum()) {
                serials.push(serial);
            }
        }
        assert!(serials.len() >= 2);
        assert_eq!(link.outstanding, MIN_FLIGHT);
        assert!(link.blocked(true));
        assert!(!link.blocked(false));
        assert!(link.sent(1).is_none());
        for serial in serials {
            link.ack(serial).unwrap();
        }
        assert_eq!(link.outstanding, 0);
        assert_eq!(link.bytes, 1);
        assert!(!link.blocked(true));
    }

    #[test]
    fn a_slow_transport_has_bounded_batches_and_a_separate_interactive_reserve() {
        let mut link = Flight::new();
        let first = link.sent(link.limit / 2).unwrap();
        let second = link.sent(link.limit / 2).unwrap();
        assert!(link.blocked(true));
        assert!(!link.blocked(false));
        for _ in 0..RESERVE / 1024 {
            assert_eq!(link.quantum(), 1024);
            assert!(link.sent(1024).is_none());
        }
        assert!(link.blocked(false));
        link.ack(first).unwrap();
        assert!(!link.blocked(true));
        assert!(link.ack(second + 1).is_err());
    }
}
